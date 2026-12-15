export type SaveStatus='idle'|'pending'|'saving'|'saved'|'error';

// Serial writes keep the expected value tied to the last acknowledgement.
// A slow write must never replace newer input, even when the user undoes it.
export class AutoSave<T> {
  private timer?:ReturnType<typeof setTimeout>;
  private running?:Promise<void>;
  private listeners=new Set<()=>void>();
  private state:{value:T;status:SaveStatus;error?:unknown};
  private base:T;
  private readonly write:(value:T,expected:T)=>Promise<void>;
  private readonly delay:number;
  constructor(base:T,write:(value:T,expected:T)=>Promise<void>,delay=800){
    this.base=base;
    this.write=write;
    this.delay=delay;
    this.state={value:base,status:'idle'};
  }
  snapshot=()=>this.state;
  subscribe=(callback:()=>void)=>{
    this.listeners.add(callback);
    return ()=>{this.listeners.delete(callback)};
  };
  private publish(status:SaveStatus,value=this.state.value,error?:unknown){
    this.state={value,status,error};
    for(const callback of this.listeners)callback();
  }
  change(value:T){
    clearTimeout(this.timer);
    if(this.running){this.publish('saving',value);return}
    if(value===this.base){this.publish('idle',value);return}
    this.publish('pending',value);
    this.timer=setTimeout(()=>void this.flush(),this.delay);
  }
  flush(retry=false){
    clearTimeout(this.timer);
    if(this.running)return this.running;
    if(this.state.status==='pending'||(retry&&this.state.status==='error')){
      this.running=this.commit();
    }
    return this.running;
  }
  private async commit(){
    this.publish('saving');
    try{
      while(this.state.value!==this.base){
        const value=this.state.value;
        await this.write(value,this.base);
        this.base=value;
      }
      this.publish('saved');
    }catch(error){
      this.publish('error',this.state.value,error);
    }finally{this.running=undefined}
  }
}
