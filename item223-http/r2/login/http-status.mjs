// Unknown HTTP errors must not destroy a valid login.
export function httpFailure(status){
  if(status===401)return 'login_required'
  if(status===403)return 'permission_denied'
  if(status===429)return 'rate_limited'
  if(status>=500)return 'network_error'
  return 'http_status'
}
