"""Run the real host and Chromium with a deterministic agent and loopback page."""
import base64
import http.server
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import urllib.parse
import uuid

ROOT = Path(__file__).resolve().parents[1]
TOKEN = 'local-preview-integration-test-00000'

class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type','text/html')
        self.end_headers()
        self.wfile.write(b"""<label>Title<input id="field"></label>
        <button onclick="document.querySelector('output').textContent='Saved '+field.value">Save</button>
        <output></output>""")

with tempfile.TemporaryDirectory() as temp, http.server.ThreadingHTTPServer(('127.0.0.1',0),Page) as web:
    threading.Thread(target=web.serve_forever,daemon=True).start()
    project=Path(temp)/'project'
    (project/'docs').mkdir(parents=True)
    (project/'docs/plan.md').write_text('# Plan\n![test](pic.png)')
    (project/'docs/pic.png').write_bytes(b'test-image')
    screenshot=Path(temp)/'preview 图.png'
    screenshot.write_bytes((ROOT/'assets/desktop/setup/cove-day.png').read_bytes())
    outside=Path(temp)/'private.md'
    outside.write_text('outside')
    (project/'link.md').symlink_to(outside)
    env=dict(os.environ,CALA_LISTEN='127.0.0.1:0',CALA_TOKEN=TOKEN,CALA_DATA_DIR=temp,
             CALA_CODEX_BIN=str(ROOT/'scripts/fixtures/codex.py'))
    host=subprocess.Popen([ROOT/'target/debug/cala-core'],env=env,stderr=subprocess.PIPE,text=True)
    viewer=None
    try:
        startup=host.stderr.readline()
        assert 'listening on' in startup,startup
        base='http://'+startup.split('listening on ')[1].split()[0]
        def request(path,body=None,method=None,status=200):
            req=urllib.request.Request(base+path,data=None if body is None else json.dumps(body).encode(),
                method=method,headers={'Authorization':'Bearer '+TOKEN,'Content-Type':'application/json',**({'Idempotency-Key':str(uuid.uuid4())} if path.startswith('/v1/hosts/') and (body is not None or method=='DELETE') else {})})
            try: response=urllib.request.urlopen(req,timeout=50)
            except urllib.error.HTTPError as error:response=error
            with response:
                data=response.read()
                assert response.status==status,(path,response.status,data)
                return json.loads(data) if response.headers.get_content_type()=='application/json' else data
        prj=request('/v1/projects',{'name':'Cala Test','workdir':str(project)})
        topic=request('/v1/topics',{'title':'Preview','project_id':prj['id']})
        def task():
            t=request('/v1/tasks',dict(topic_id=topic['id'],title='Preview',
                prompt=f'fixture-preview http://127.0.0.1:{web.server_port}\n![preview]({screenshot.as_uri()})'))
            return '/v1/tasks/'+t['id']
        route=task()
        request(route+'/run',{})
        for _ in range(500):
            state=request(route)['status']
            if state!='running':break
            time.sleep(.1)
        assert state=='completed',request('/v1/events?after=0')
        assert request(route+'/file?path=docs/plan.md').startswith(b'# Plan')
        assert request(route+'/file?path=docs/pic.png')==b'test-image'
        edit=dict(path='docs/plan.md',expected=(project/'docs/plan.md').read_text(),text='# Updated')
        assert request(route+'/file',edit,'PUT')['saved']
        request(route+'/file',dict(edit,text='stale'),'PUT',409)
        assert request(route+'/file?path=docs/plan.md')==b'# Updated'
        for path in ['link.md','../private.md']:
            request(route+'/file',dict(edit,path=path,expected='outside'),'PUT',400)
            assert outside.read_text()=='outside'
            request(route+'/file',{'path':path},status=400)
        events=request('/v1/events?after=0')['events']
        reply=next(e for e in events if e['kind']=='agent.frame' and e['payload'].get('params',{}).get('item',{}).get('type')=='agentMessage' and e['payload']['method']=='item/completed')
        def reply_image(path,event=reply['id']):
            return '/file?'+urllib.parse.urlencode(dict(path=path,event=event))
        assert request(route+reply_image(screenshot))==screenshot.read_bytes()
        request(route+reply_image(screenshot,next(e['id'] for e in events if e['kind']=='started')),status=400)
        request(task()+reply_image(screenshot),status=400)
        request(route+reply_image(ROOT/'assets/desktop/setup/cove-day.png'),status=400)
        request(route+reply_image(outside),status=400)
        assert {'file.opened','browser.opened'} <= {e['kind'] for e in events}
        assert 'Saved Cala' in request(route+'/browser/snapshot',{})['snapshot']
        image=request(route+'/browser/screenshot',{})
        assert base64.b64decode(image['data']).startswith(b'\x89PNG')
        request(task()+'/browser/snapshot',{},status=400)
        request(route+'/browser',method='DELETE')
        request(route+'/browser/snapshot',{},status=400)
        if sys.platform == 'darwin':
            # Check the rendered counts with the same system fonts as the desktop app.
            invite=request('/v1/pairing/invites',{'local_url':base})
            subprocess.run(['node',ROOT/'scripts/smoke_changes_ui.cjs',base,route.split('/')[-1]],
                           input=invite['qr_payload']['code'],text=True,check=True)
        invite=request('/v1/pairing/invites',{'local_url':base})
        viewer=subprocess.Popen([ROOT/'target/debug/cala-core'],env=dict(env,CALA_DATA_DIR=str(Path(temp)/'viewer')),stderr=subprocess.PIPE,text=True)
        base='http://'+viewer.stderr.readline().split('listening on ')[1].split()[0]
        remote=request('/v1/peers',{'name':'executor','device_name':'viewer','qr_payload':invite['qr_payload']})
        peer='/v1/hosts/'+remote['host_id']+route.removeprefix('/v1')
        assert request(peer+reply_image(screenshot))==screenshot.read_bytes()
        screenshot.write_bytes(b'not an image')
        request(peer+reply_image(screenshot),status=400)
        request(peer+'/browser/open',{'url':f'http://localhost:{web.server_port}'})
        request(peer+'/browser/fill',{'role':'textbox','name':'Title','value':'Remote'})
        request(peer+'/browser/click',{'role':'button','name':'Save'})
        assert 'Saved Remote' in request(peer+'/browser/snapshot')['snapshot']
        assert base64.b64decode(request(peer+'/browser/screenshot')['data']).startswith(b'\x89PNG')
        request(peer+'/browser',method='DELETE')
        print('PASS: real Chromium, ordinary Task MCP, HTTP on same page, scoped Markdown and images, isolation and close')
    finally:
        if viewer:
            viewer.terminate()
            viewer.wait(timeout=10)
        host.terminate()
        host.wait(timeout=10)
        web.shutdown()
