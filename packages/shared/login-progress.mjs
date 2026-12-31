// Never send page content, login inputs or raw errors to the terminal.
const stages = new Set(['opening','manual_login','manual_challenge','select_shop','reuse','restore','identity','confirm'])
let previous
export function progress(stage) {
  if (process.env.OMNISHOP_LOGIN_PROGRESS !== '1' || !stages.has(stage) || previous === stage) return
  previous = stage
  process.stderr.write('login:' + stage + '\n')
}
