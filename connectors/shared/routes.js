import {createHash} from 'node:crypto';

// A retry of the same chat action must reach the executor with the same UUID.
export function operationKey(...parts) {
  const bytes=createHash('sha256').update(JSON.stringify(parts)).digest().subarray(0,16);
  bytes[6]=(bytes[6]&15)|0x50;
  bytes[8]=(bytes[8]&63)|0x80;
  const hex=bytes.toString('hex');
  return [hex.slice(0,8),hex.slice(8,12),hex.slice(12,16),hex.slice(16,20),hex.slice(20)].join('-');
}
export const local='local';
export const qualified=(host,id)=>host===local?id:host+':'+id;
export class Routes {
  constructor(cala,state,installation){Object.assign(this,{cala,state,installation})}
  request(host,path,body,method,key){
    const prefix=host===local?'/v1':'/v1/hosts/'+encodeURIComponent(host);
    return this.cala(prefix+'/'+path,body,method,key);
  }
  async devices(){
    const {peers}=await this.cala('/v1/peers');
    return [{host_id:local,name:'本机',state:'online'},...peers];
  }
  mappings(anchor){return this.state.get('routes:'+anchor)||{}}
  project(anchor,host){return host===local?anchor:this.mappings(anchor)[host]}
  remember(anchor,host,project){
    if(host!==local){
      const key='routes:'+anchor;
      const routes=this.mappings(anchor);
      if(routes[host] && routes[host]!==project)throw Error('此设备已绑定其他项目，请重新打开卡片');
      const ownerKey='mapped:'+qualified(host,project);
      const owner=this.state.get(ownerKey);
      if(owner && owner!==anchor)throw Error('远端项目已绑定其他项目');
      this.state.set(ownerKey,anchor);
      this.state.set(key,{...routes,[host]:project});
    }
  }
  write(host,path,body,action,method='POST'){
    return this.request(host,path,body,method,operationKey(this.installation,host,path,action));
  }
}
