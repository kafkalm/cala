// Exercise terminal image protocols via GPUI, Core and zsh.
const fs=require('node:fs');
const path=require('node:path');
const {execFileSync}=require('node:child_process');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const assert=require('node:assert/strict');
const {fullscreen,collapse,context,workspace}=require('./tools-fixture.cjs');
const enter=[...fullscreen,...collapse,'key=cmd-t','until=term_ready:true,term_cols:56,term_rows:36','wait=900'];
async function folder(c){
  const {root}=await workspace(c);
  const dir=path.join(root,'退款 记录','当月 核对');
  fs.mkdirSync(dir,{recursive:true});
  fs.writeFileSync(path.join(dir,'ledger.txt'),'本月');
  const receipt=path.join(c.env.HOME,'terminal-directory');
  await native(c,[...fullscreen,'tap=退款~记录',...context('当月 核对'),'tap=在终端中打开',
    'until=tab:terminal,term_ready:true,term_cwd:当月 核对,tabs:1','wait=800','term-folder',
    'text=pwd -P > ~/terminal-directory','key=enter','wait=550',
    'text=cat led','until=term_choice:ledger.txt','term-folder-complete','key=ctrl-u',
    'key=cmd-w','until=tabs:0,tools:true,files:true']);
  assert.equal(fs.readFileSync(receipt,'utf8'),fs.realpathSync(dir)+'\n');
}
function script(c,name,code){
  const file=path.join(c.dir,name+'.py');
  fs.writeFileSync(file,code);
  return ['text=python3 "' + file + '"','key=enter'];
}
function imageInputs(c){
  // Shared with terminal-reference.cjs. Two 32×32 frames, red then blue, 120 ms each.
  const gif='R0lGODlhIAAgAPAAAP8AAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQADAAAACwAAAAAIAAgAAACHoSPqcvtD6OctNqLs968+w+G4kiW5omm6sq27gubBQAh+QQADAAAACwAAAAAIAAgAIAAAP8AAAACHoSPqcvtD6OctNqLs968+w+G4kiW5omm6sq27gubBQA7';
  const probe=script(c,'probe',String.raw`import tty,termios,select,os
saved=termios.tcgetattr(0)
try:
 tty.setraw(0)
 os.write(1,b'\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b]1337;Capabilities\x1b\\\x1b[c')
 reply=b''
 while not reply.endswith(b'c') and select.select([0],[],[],1)[0]:
  reply+=os.read(0,512)
 assert reply.startswith(b'\x1b_Gi=31;OK\x1b\\') and b';4;' in reply
 open(__file__+'.verified','w').close()
finally:
 termios.tcsetattr(0,termios.TCSANOW,saved)
`);
  const [png,jpeg]=execFileSync('python3',['-c',[
    'from PIL import Image','import io,base64',
    'for fmt in ("PNG","JPEG"):',' buf=io.BytesIO()',' Image.new("RGB",(32,32),(0,255,0)).save(buf,fmt)',
    ' print(base64.b64encode(buf.getvalue()).decode())'].join('\n')],{encoding:'utf8'}).trim().split('\n');
  const file=path.join(c.dir,'layer.png');
  fs.writeFileSync(file,Buffer.from(png,'base64'));
  const cat=(name,data)=>{
    const loc=path.join(c.dir,name);
    fs.writeFileSync(loc,data);
    return ['text=cat "'+loc+'"','key=enter','wait=460'];
  };
  const kitty=(params,data='')=>'\x1b_G'+params+';'+data+'\x1b\\';
  const show=data=>'\x1b]1337;File=inline=1;width=32px:'+data+'\x07\n';
  const clear='\x1b[2J\x1b[H';
  const chunks=kitty('a=T,f=100,i=42,q=2,C=1,c=4,r=2,m=1',png.slice(0,64))+kitty('q=2,m=0',png.slice(64));
  const green=cat('green','\x1b[?1049h'+clear+chunks+'\n\n');
  const del=cat('remove',kitty('a=d,d=I,i=42,q=2'));
  const sixel=cat('sixel',clear+'\x1bPq#1;2;100;0;0#1!12~\x1b\\\n');
  const files=cat('files','\x1b[?1049l'+clear+show(png)+show(jpeg)+show(gif));
  const large=cat('scroll','more\n'.repeat(105));
  const local=cat('local',clear+kitty('a=T,f=100,t=f,i=230,q=2',Buffer.from(file).toString('base64'))+'\n');
  const checker=Buffer.alloc(256*288*4);
  for(let i=0;i<256*288;i++){
    const shade=((i>>1)^(i>>9))&1?255:0;
    checker.fill(shade,4*i,4*i+3);
    checker[4*i+3]=255;
  }
  const bits=require('node:zlib').deflateSync(checker).toString('base64');
  const small=cat('small',clear+kitty('a=T,f=32,o=z,s=256,v=288,c=1,r=1,i=92,q=2,C=1',bits)+'\n');
  const detail=cat('detail',clear+kitty('a=p,i=92,c=16,r=8,C=1,q=2')+'\n'.repeat(8));
  const reset=cat('reset','\x1bcOK\n');
  return {probe,green,del,sixel,files,large,local,small,detail,reset};
}
module.exports={imageInputs,images};

async function images(c,step=86){
  const {probe,green,del,sixel,files,large,local,small,detail,reset}=imageInputs(c);
  const animation=Array.from({length:8},(_,i)=>['wait='+(47+i*7),'term-frame-'+i]).flat();
  await native(c,[...enter,...probe,'wait=800','term-probe',...green,'expect=term_images:1,term_image_bytes:4096','term-kitty',
    ...del,'expect=term_images:0,term_image_bytes:0','term-delete',...sixel,'term-sixel','expect=term_images:1,term_image_bytes:288',
    ...files,'term-iip','expect=term_images:3,term_image_bytes:16384',...animation,
    ...large,'scroll=20,835,332,'+step,'wait=220','term-scroll-images',
    'scroll=32,835,332,'+step,'wait=350','term-old-images','key=cmd-k','wait=380','expect=term_images:0,term_image_bytes:0',
    ...local,'term-local','expect=term_images:1','key=cmd-k','wait=320',...small,'term-thumbnail','expect=term_images:1',
    ...detail,'term-restored','expect=term_images:1,term_image_bytes:294912',...reset,'expect=term_images:0,term_image_bytes:0','term-reset']);
  fs.accessSync(path.join(c.dir,"probe.py.verified"));
  execFileSync('python3',['-c',[
    'from PIL import Image','def pixel(name,dy=0):',' with Image.open("native-term-"+name+".png") as im:','  return im.getpixel((1474,(196+dy)*2))[:3]',
    'def green(p):return p[1]>244 and p[0]<15 and p[2]<15',
    'for name in ("kitty","local"):assert green(pixel(name)),(name,pixel(name))',
    'assert not green(pixel("delete"))','assert pixel("sixel")== (255,0,0), pixel("sixel")',
    'assert green(pixel("iip")) and green(pixel("iip",36)),(pixel("iip"),pixel("iip",36))',
    'with Image.open("native-term-restored.png") as pic:',
    ' colors={pic.getpixel((x,y))[:3] for x in range(1480,1550) for y in range(414,472)}',
    ' assert {(255,255,255),(0,0,0)}<=colors,sorted(colors)[:10]',
    'with Image.open("native-term-thumbnail.png") as pic:',
    ' assert 90<pic.getpixel((1474,394))[0]<170',
    'colors={pixel("frame-"+str(i),72) for i in range(8)}',
    'assert {(255,0,0),(0,0,255)} <= colors,colors','print("PASS PNG JPEG GIF Kitty direct + host-file + deletion + full-resolution redisplay, SIXEL pixels")'
  ].join('\n')],{cwd:c.out,stdio:'inherit'});
  console.log('PASS image protocol and both GIF frames');
}
const scenarios={images,folder};
if(require.main===module)withCore(scenarios[process.argv[2]||'images']).catch(e=>{console.error(e);process.exitCode=1});
