"""Run real Pi and DSH tasks with the executor's Cala ChatGPT authorization."""
import secrets
import os,json,time,urllib.request,tempfile,subprocess,socket
from pathlib import Path
root=Path(__file__).resolve().parents[1]
account_dir=Path(os.environ.get('CALA_DATA_DIR', Path.home()/'.cala'))/'chatgpt'
assert (account_dir/'default.json').is_file(), 'Run node scripts/chatgpt-login.mjs on the executor first'
with tempfile.TemporaryDirectory(prefix='cala-live-gateway-') as tmp:
 with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
 env=dict(os.environ,CALA_DATA_DIR=tmp+'/data',CALA_LISTEN=f'127.0.0.1:{port}',CALA_TOKEN='cala-live-check-only-0000000000000000',PI_CODING_AGENT_DIR=tmp+'/pi',DSH_HOME=tmp+'/dsh',CALA_RUN_TIMEOUT_SECS='120')
 Path(tmp+'/work').mkdir()
 Path(tmp+'/data').mkdir()
 (Path(tmp)/'data/chatgpt').symlink_to(account_dir.resolve(),target_is_directory=True)
 with tempfile.TemporaryFile() as log:
  proc=subprocess.Popen([str(root/'target/debug/cala-core')],env=env,stdout=log,stderr=log)
  def req(path,body=None):
   r=urllib.request.Request(f'http://127.0.0.1:{port}'+path,data=None if body is None else json.dumps(body).encode(),headers={'Authorization':'Bearer '+env['CALA_TOKEN'],'Content-Type':'application/json'})
   with urllib.request.urlopen(r,timeout=45) as out:return json.load(out)
  try:
   for i in range(100):
    try:req('/health');break
    except Exception:time.sleep(.1)
   work = Path(tmp)/'work'
   marker = secrets.token_hex(16)
   (work/'verification.txt').write_text(marker)
   subprocess.run(['git','init','-q',str(work)],check=True)
   subprocess.run(['git','-C',str(work),'add','verification.txt'],check=True)
   subprocess.run(['git','-C',str(work),'-c','user.name=Cala','-c','user.email=test@localhost','commit','-qm','fixture'],check=True)
   project=req('/v1/projects',{'name':'Gateway verification','workdir':tmp+'/work','default_worktree':False})
   for agent in ('pi','dsh'):
    catalog=req(f'/v1/agents/{agent}/models?provider_id=native-codex')
    models=catalog['models']; model=models[0];print(agent,'subscription catalog:',len(models),'models',flush=True)
    topic=req('/v1/topics',{'project_id':project['id'],'title':'Gateway verification','worktree':False})
    task=req('/v1/tasks',{'topic_id':topic['id'],'title':'Gateway verification','prompt':'Read verification.txt from this working directory using a tool and reply with its contents.','agent':agent,'provider_id':'native-codex','model':model['id']})
    tid=task['id'];req('/v1/tasks/'+tid+'/run',{})
    for i in range(120):
     value=req('/v1/tasks/'+tid)
     state=value.get('status')
     if i%10==0:print('Task status:',state,flush=True)
     if state in ('completed','failed','interrupted'):
      print('Final:',state,flush=True)
      history=req('/v1/tasks/'+tid+'/session/history')
      entries=history['entries']
      while history.get('next_after'):
       history=req('/v1/tasks/'+tid+'/session/history?after='+str(history['next_after']))
       if not history['entries']:break
       entries+=history['entries']
      output=''.join(e['text'] for e in entries if e['role'].startswith('assistant'))
      print('Verified reply marker:', marker in output,flush=True)
      assert marker in output

      assert state=='completed'
      break
     time.sleep(1)
    else:raise AssertionError('timeout')
  finally:proc.terminate();proc.wait(timeout=10)
