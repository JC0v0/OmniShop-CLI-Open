const keys = new Set(('begin_date end_date date_type activity_id is_activity operate_type content_type terminal_code index_selected '+
 'traffic_channel page_no page_size a_type range_type account_type category_code product_status is_asc channel product_tab only_abnormal '+
 'sort_field sale_type terminal_type cate_ids cate_ids_original only_drop_gmv only_drop_product_show use_customize_gmv use_customize_product_show '+
 'abnormal_threshold_gmv abnormal_threshold_product_show new_version module_id page_id trend_type time exp_version pay_account_type fans_account_type '+
 'begin_date_format rank_type brand_type industry_id category_id data_key compare_type').split(' '))
export function publicQuery(qs){
 const out={}
 for(const [key,value] of qs){
   if(!keys.has(key))continue
   if(Object.hasOwn(out,key)||value.length>1500||(!/^[\w,:./ \[\]-]*$/.test(value) &&
     !(key==='begin_date_format'&&/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\+08:00$/.test(value))))throw Error('unsupported_query')
   out[key]=value
 }
 return out
}
