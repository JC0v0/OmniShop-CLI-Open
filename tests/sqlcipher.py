"""Cross-platform driver smoke test. Optionally use the previous DLL for a round trip."""
import ctypes as c
from pathlib import Path
import secrets
import sys
import tempfile


def load(path):
    options = {"winmode": 0x800} if sys.platform == "win32" else {}
    lib = c.CDLL(str(Path(path).resolve()), **options)
    ptr = c.c_void_p
    lib.sqlite3_open_v2.argtypes = [c.c_char_p, c.POINTER(ptr), c.c_int, c.c_char_p]
    lib.sqlite3_key.argtypes = [ptr, c.c_char_p, c.c_int]
    lib.sqlite3_exec.argtypes = [ptr, c.c_char_p, ptr, ptr, ptr]
    lib.sqlite3_close_v2.argtypes = [ptr]
    for name in ("busy_timeout", "prepare_v2", "bind_blob", "step", "finalize",
                 "column_blob", "column_bytes"):
        getattr(lib, "sqlite3_" + name)
    return lib


def run(lib, path, key, sql, *, create=False, reject=False):
    db = c.c_void_p()
    rows = []

    @c.CFUNCTYPE(c.c_int, c.c_void_p, c.c_int, c.POINTER(c.c_char_p), c.c_void_p)
    def collect(_, count, values, names):
        rows.append(values[0])
        return 0

    assert lib.sqlite3_open_v2(str(path).encode(), c.byref(db), 6 if create else 2, None) == 0
    try:
        assert lib.sqlite3_key(db, key, len(key)) == 0
        rc = lib.sqlite3_exec(db, sql, collect, None, None)
        assert rc == (26 if reject else 0), rc  # SQLITE_NOTADB for wrong key
        return rows
    finally:
        assert lib.sqlite3_close_v2(db) == 0


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Assertions must be enabled")
    new = load(sys.argv[1])
    previous = load(sys.argv[2]) if len(sys.argv) == 3 else new
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "accounts.db"
        key = secrets.token_bytes(32)
        version = run(previous, path, key, b"""
            PRAGMA cipher_version;
            PRAGMA application_id=223051;
            CREATE TABLE accounts(binding BLOB PRIMARY KEY, record BLOB NOT NULL) WITHOUT ROWID;
            INSERT INTO accounts VALUES(x'01', x'AA');
        """, create=True)
        assert not path.read_bytes().startswith(b"SQLite format 3")
        assert run(new, path, key, b"""
            PRAGMA cipher_version;
            PRAGMA application_id;
            SELECT hex(record) FROM accounts;
            UPDATE accounts SET record=x'BB';
        """) == [b"4.22.0 community", b"223051", b"AA"]
        query = b"SELECT hex(record) FROM accounts"
        assert run(new, path, key, query) == [b"BB"]
        run(new, path, secrets.token_bytes(32), query, reject=True)
        assert run(previous, path, key, query) == [b"BB"]
        assert new.sqlite3_shutdown() == 0
        if previous is not new:
            assert previous.sqlite3_shutdown() == 0
        print("PASS encrypted read/write, reopen, wrong-key rejection and rollback from", version)
