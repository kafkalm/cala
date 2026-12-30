// Exercise the same navigation path as references.cjs main, welcome, form and more.
const { withCore } = require('./core.cjs');
const { native } = require('./native.cjs');
const start = 'wait=710 until=connected:true wait=1950 move=5,3 ';
const show = (c, actions, prefs) => native(c, (start + actions).trim().split(/\s+/), null, prefs);
const scenes = {
  focus: (c) =>
    show(c,
      'key=tab wait=240 focus=save key=cmd-n wait=480 expect=modal:true focus=inside ' +
      'key=tab wait=80 focus=moved '.repeat(14) +
      'key=shift-tab wait=80 focus=moved '.repeat(14) +
      'key=escape wait=400 expect=modal:false focus=back ' +
      'key=cmd-n wait=400 click=852,307 move=5,3 wait=270 focus=inside ' +
      'key=shift-tab wait=180 focus=moved key=tab wait=170 focus=moved key=shift-tab wait=160 focus=moved ' +
      'key=enter wait=550 focus=inside key=tab wait=170 focus=moved text=键盘 wait=310 expect=prompt:2,submit:true key=escape wait=440 expect=modal:false focus=back'),

  empty: (c) => show(c, 'empty-light click=36,30 until=theme:true wait=680 empty-dark'),
  sidebar: (c) =>
    show(c, `
    tap=收起项目侧栏 wait=360 expect=rail:true tap=展开项目侧栏 wait=360 expect=rail:false
    click=84,84 wait=300 expect=switcher:true spaces click=107,171 wait=520 expect=form_kind:Space new-space
    key=escape wait=310 click=68,210 wait=450 new-group text=工具组 wait=250 key=enter wait=320 expect=groups:1
    click=228,314 wait=570 expect=form_kind:Project,cloning:false new-project
    click=832,293 wait=460 expect=cloning:true clone text=https://github.com/example/rust.git wait=380 expect=name_len:4 clone-ready
  `),
  home: (c) =>
    show(
      c,
      `
    button=看板菜单 board-light click=36,30 until=theme:true wait=740 board-dark click=36,30 until=theme:false wait=720
    click=1367,86 move=5,3 until=modal:true wait=430 topic key=escape wait=430
    click=1298,31 move=5,3 wait=560 notifications key=escape wait=440
    click=1357,30 move=5,3 wait=870 bot click=1400,91 wait=440
    click=65,354 move=5,3 wait=650 project click=1150,303 move=5,3 until=status:completed wait=790 button=添加附件 session
    click=995,85 wait=420 key=cmd-k wait=490 expect=goto:true,error:false search
  `,
    ),
  settings: (c) =>
    show(
      c,
      `
    tap=用户设置 move=5,3 wait=490 expect=settings:0 settings
    click=347,239 move=5,3 wait=650 expect=settings:1 settings-2
    click=1150,325 move=5,3 wait=380 expect=preference:true shortcut-menu key=escape wait=320
    scroll=-23,1182,754 move=5,3 wait=320 shortcut-bottom
    click=331,328 move=5,3 wait=820 expect=settings:2 settings-3
    connectors click=1257,116 move=5,3 wait=450 host-select key=escape wait=430
    click=345,363 move=5,3 wait=1310 expect=settings:3 settings-4 wait=420 devices
    click=341,404 move=5,3 wait=440 until=agents_loaded:true wait=350 expect=settings:4 settings-5
    click=353,491 move=5,3 wait=920 expect=settings:5 settings-6
    click=343,529 move=5,3 wait=720 expect=settings:6 settings-7
    click=344,193 move=5,3 wait=480 expect=settings:0 click=757,178 move=5,3 wait=710 voice
  `,
    ),
  device: (c) =>
    show(c, `
      click=207,836 wait=470 click=329,359 wait=900 wait=910 expect=settings:3,device_scroll:0
      scroll=-20,1167,548 wait=540 click=655,665 wait=470 move=5,3 device-disks
      click=655,665 wait=520 click=706,752 wait=660 expect=concurrency:true
      scroll=-12,859,763 move=5,3 wait=570 device-advanced
      move=1416,792 wait=270 drag=1416,792,1416,61 move=5,3 wait=440 expect=device_scroll:0
      click=333,237 wait=490 expect=settings:1 click=1140,265 wait=320 expect=preference:true
      key=down key=escape wait=210 expect=preference:false,bindings:0
    `),
  form: async (c) => {
    const project =
      'click=1364,87 wait=390 click=850,300 move=5,3 wait=380 topic-project click=810,436 move=5,3 wait=590 topic-selected ';
    await show(
      c,
      project +
        'click=758,515 wait=420 expect=teams:true topic-team click=947,486 move=5,3 wait=480 expect=teams:true,racing:true topic-race-team',
    );
    await show(
      c,
      project.replace(' topic-project ', ' ').replace(' topic-selected ', ' ') +
        `
       click=509,641 move=5,3 wait=480 topic-branch key=escape wait=410
       click=650,573 move=5,3 wait=760 topic-agent key=escape wait=510
       click=939,513 move=5,3 wait=480 expect=racing:true topic-race click=500,619 move=5,3 wait=430 topic-race3
    `,
    );
  },
  tools: (c) =>
    show(
      c,
      `
    click=65,354 wait=330 click=1150,302 until=status:completed wait=780 tap=展开会话 move=5,3 wait=610 button=收回会话 expanded
    key=cmd-f wait=310 text=退款 until=hit:true wait=520 find tap=下一个匹配项 wait=310 tap=上一个匹配项 wait=260 expect=hit:true key=escape wait=540
    click=1097,818 move=5,3 until=context:true wait=680 context key=escape wait=490
    click=622,818 move=5,3 wait=880 chat-agent key=escape wait=460
    tap=显示工具区 move=5,3 wait=930 expect=tools:true,files:true button=收起工具区 workspace
    tap=新建工具标签 wait=340 click=1040,216 move=5,3 until=tab:browser wait=420
    click=1149,137 wait=340 click=1040,256 move=5,3 until=tab:side,tabs:2,files:false wait=500
    key=cmd-t move=5,3 until=tab:terminal,tabs:3,panes:1,files:false wait=1190 task-terminal
  `,
    ),
};
const name = process.argv[2];
if (name === 'empty') process.env.EMPTY = '1';
withCore(scenes[name]).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
