"""Bilingual scenarios for the test Codex peer used by scripts/readme/capture.cjs."""
import subprocess
import time
from pathlib import Path

from delegation import cli

CHECKS = {
    '保存标签页顺序': '已记录标签页顺序',
    '恢复终端目录': '已恢复工作目录',
    '验证项目切换': '项目切换验证通过',
    'Save tab order': 'Saved the tab order',
    'Restore shell paths': 'Restored the working directory',
    'Test project switching': 'Project switch verified',
}


def board_turn(prompt, model, thread, turn, complete, event, send, waiting):
    zh = not prompt.isascii()
    if prompt in ('恢复工具标签页', 'Restore tool tabs'):
        jobs = [job for job in CHECKS if job.isascii() != zh]
        for i, job in enumerate(jobs):
            cli('task', 'dispatch', '--request', f'tab{i}', '--wait', job)
        Path('tabs.txt').write_text('\n'.join(jobs))
        subprocess.run(['git', 'add', 'tabs.txt'], check=True)
        subprocess.run(['git', 'commit', '-qm', 'feat(tabs): restore tool tabs'], check=True)
        complete(turn, text='三项检查已完成' if zh else '3 checks complete')
    elif prompt in CHECKS:
        complete(turn, text=CHECKS[prompt])
    elif prompt in ('核对退款金额', 'Check cart totals'):
        Path('totals.txt').write_text(prompt)
        complete(turn, text='退款金额已核对' if zh else 'Cart totals verified')
    elif prompt in ('对比终端布局方案', 'Compare terminal layouts'):
        # Keep B and E running while the other three candidates finish.
        if model == 'fixture-lead':
            complete(turn, text='左右分栏布局' if zh else 'Split view')
        elif model != 'fixture-worker':
            # The board previews the last answer. Finish the default agent (C) last.
            time.sleep(1)
            complete(turn, text='垂直布局' if zh else 'Stacked view')
    elif prompt in ('排查重复的支付回调', 'Trace duplicate webhooks'):
        event('item/agentMessage/delta', dict(threadId=thread, turnId=turn, itemId='msg',
              delta='正在核对回调日志' if zh else 'Checking delivery logs'))
    elif prompt in ('验证局域网设备配对', 'Test local pairing', '运行订单回归测试', 'Choose a refund retry policy'):
        params = dict(threadId=thread, turnId=turn, itemId='item-choice')
        if prompt in ('验证局域网设备配对', 'Test local pairing'):
            method = 'item/commandExecution/requestApproval'
            params.update(command='cala pair', cwd=str(Path.cwd()),
                          reason='允许局域网配对吗？' if zh else 'Allow local pairing?')
        else:
            method = 'item/tool/requestUserInput'
            params['questions'] = [dict(id='choice', header='退款' if zh else 'Refund',
                question='允许重试退款吗？' if zh else 'Retry failed refunds?',
                options=None, isOther=True, isSecret=False)]
        waiting[901] = (turn, 'question' if 'questions' in params else 'command')
        send(dict(id=901, method=method, params=params))
    else:
        return False
    return True
