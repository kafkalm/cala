// Reuse the completed Checkout topic in the isolated Core. Exercise real
// selection and the search layout, which inserts a row above the message.
const { withCore } = require('./core.cjs');
const { native } = require('./native.cjs');
const enter =
  'wait=600 wait=1550 click=65,354 wait=320 click=1150,302 until=status:completed move=5,3 wait=680 ';
withCore(async (c) => {
  for (const size of [13, 14, 16, 17, 18, 20, 15]) {
    await native(c, (enter + 'bubble-' + size).split(' '), null, { chat_size: size });
  }
  await native(c, (enter + 'bubble-dark').split(' '), null, { theme: 'dark' });
  await native(
    c,
    (
      enter +
      'key=cmd-f wait=320 text=退款 wait=440 bubble-hit key=escape wait=380 bubble-cancel drag=1310,194,1398,194 wait=390 bubble-select selected=核对退款金额'
    ).split(' '),
  );
  const { prepareStory } = require('./story-test.cjs');
  await prepareStory(c, '核对退款金额，核对退款金额，核对退款金额，核对退款金额，核对退款金额。');
  await prepareStory(c, '核对退款金额\n核对退款金额');
  await native(c, (enter + 'bubble-wrap expect=turns:3,error:false').split(' '));
  require('node:child_process').execFileSync(
    'python3',
    [require('node:path').join(__dirname, 'bubble_metrics.py'), c.out],
    { stdio: 'inherit' },
  );
}).catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
