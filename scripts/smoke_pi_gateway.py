#!/usr/bin/env python3
"""Exercise the real Pi ACP adapter against a local Responses fixture (no paid calls).
Usage: CALA_PI_BIN=/path/to/openma-pi-acp python3 scripts/smoke_pi_gateway.py
"""
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ROOT = Path(__file__).resolve().parents[1]
binary = os.environ.get('CALA_PI_BIN') or shutil.which('openma-pi-acp')
assert binary, 'Install @openma/pi-acp and @earendil-works/pi-coding-agent first'
capability = 'local-gateway-capability'
requests = []

class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args): pass
    def do_GET(self):
        self.send_error(404)  # Pi falls back from WebSocket to SSE.
    def do_POST(self):
        assert self.path == '/responses', self.path
        assert self.headers['Authorization'] == 'Bearer ' + capability
        payload = self.rfile.read(int(self.headers['Content-Length']))
        requests.append(payload)
        message = {'id':'msg_1','type':'message','role':'assistant','status':'completed','content':[{'type':'output_text','text':'Gateway works','annotations':[]}]}
        response = {'id':'resp_1','status':'completed','output':[message],'usage':{'input_tokens':10,'output_tokens':3,'total_tokens':13}}
        events = [
            {'type':'response.created','response':{'id':'resp_1','status':'in_progress','output':[]}},
            {'type':'response.output_item.added','output_index':0,'item':{**message,'content':[],'status':'in_progress'}},
            {'type':'response.content_part.added','output_index':0,'content_index':0,'part':{'type':'output_text','text':'','annotations':[]}},
            {'type':'response.output_text.delta','output_index':0,'content_index':0,'delta':'Gateway works'},
            {'type':'response.output_item.done','output_index':0,'item':message},
            {'type':'response.completed','response':response},
        ]
        self.send_response(200)
        self.send_header('Content-Type','text/event-stream')
        self.end_headers()
        for event in events:
            self.wfile.write(('event: '+event['type']+'\ndata: '+json.dumps(event)+'\n\n').encode())
            self.wfile.flush()

with tempfile.TemporaryDirectory(prefix='cala-pi-gateway-') as tmp:
    home = Path(tmp)
    server = ThreadingHTTPServer(('127.0.0.1',0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    (home/'models.json').write_text(json.dumps({'providers':{'cala':{'api':'openai-responses','baseUrl':f'http://127.0.0.1:{server.server_port}','apiKey':capability,'models':[{'id':'fixture-model','reasoning':True,'input':['text'],'contextWindow':128000,'maxTokens':16384,'thinkingLevelMap':{'xhigh':'xhigh'}}]}}}))
    env = dict(os.environ, CALA_PI_GATEWAY_DIR=tmp, PI_CODING_AGENT_DIR=str(home/'pi'), PI_ACP_MODEL='cala/fixture-model', PI_ACP_TRUST_PROJECTS='true')
    with tempfile.TemporaryFile(mode='w+') as errors:
        proc = subprocess.Popen(['node',str(ROOT/'crates/cala-core/src/agents/pi_gateway.mjs'),binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errors, text=True, env=env, cwd=tmp)
        messages = queue.Queue()
        updates = []
        def read():
            for line in proc.stdout: messages.put(json.loads(line))
            messages.put(None)
        threading.Thread(target=read, daemon=True).start()
        seq = 0
        def rpc(method, params):
            global seq
            seq += 1
            proc.stdin.write(json.dumps({'jsonrpc':'2.0','id':seq,'method':method,'params':params})+'\n'); proc.stdin.flush()
            while True:
                item = messages.get(timeout=30)
                if item is None:
                    errors.seek(0); raise AssertionError(errors.read())
                if item.get('id') == seq:
                    assert 'error' not in item, item
                    return item['result']
                updates.append(item)
        try:
            rpc('initialize',{'protocolVersion':1,'clientCapabilities':{},'clientInfo':{'name':'cala-test','version':'1'}})
            session = rpc('session/new',{'cwd':tmp,'mcpServers':[]})
            sid = session['sessionId']
            options = session['configOptions']
            assert any(o.get('category')=='model' and o['currentValue']=='cala/fixture-model' for o in options), options
            rpc('session/set_config_option', {'sessionId':sid,'configId':'model','value':'cala/fixture-model'})
            rpc('session/set_config_option', {'sessionId':sid,'configId':'thinking','value':'xhigh'})
            result = rpc('session/prompt',{'sessionId':sid,'prompt':[{'type':'text','text':'Reply briefly'}]})
            assert result['stopReason']=='end_turn', result
            assert 'Gateway works' in json.dumps(updates), updates
            assert requests
            print('PASS: real Pi ACP → local Codex Responses → streamed text → end_turn')
        finally:
            proc.terminate(); proc.wait(timeout=10); server.shutdown()
