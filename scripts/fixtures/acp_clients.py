"""Expected native CLI arguments for the ACP smoke peers."""
CLIENTS = {
    "copilot": ["--acp"],
    "kimi": ["acp"],
    "qwen": ["--acp"],
    "cline": ["--acp"],
    "kilo": ["acp"],
    "kiro": ["acp"],
    "traecli": ["acp", "serve"],
    "codebuddy": ["--acp"],
    "qoder": ["--acp"],
    "grok": ["agent", "stdio"],
    "muse": ["acp"],
    "mimo": ["acp"],
    "minimax": ["acp"],
    "zcode": [],
    "hermes": ["acp"],
}

AUTO = {'kimi', 'qwen', 'traecli', 'codebuddy', 'grok', 'minimax'}
DELEGATED = {'kiro', 'zcode', 'hermes'}
# Native values in ask, auto (when available), full order.
MODES = {
    'kimi': ('default', 'auto', 'yolo'),
    'qwen': ('default', 'auto', 'yolo'),
    'traecli': ('default', 'auto', 'bypass_permissions'),
    'minimax': ('default', 'auto', 'bypassPermissions'),
    'qoder': ('default', 'yolo'),
    'muse': ('request', 'allow'),
}

def launch_args(agent, mode):
    full = mode == 'full_access'
    args = CLIENTS[agent].copy()
    if agent == 'copilot' and full:
        args.append('--allow-all')
    elif agent == 'cline':
        args.extend(['--auto-approve', str(full).lower()])
    elif agent == 'codebuddy':
        args.extend(['--permission-mode', 'bypassPermissions' if full else 'auto' if mode == 'approve_for_me' else 'default'])
    elif agent == 'grok' and full:
        args.insert(1, '--always-approve')
    return args

def check_mode(agent, mode, args, env, selected, meta):
    import json
    full = mode == 'full_access'
    auto = mode == 'approve_for_me'
    assert args == launch_args(agent, mode), (agent, mode, args)
    if agent in MODES:
        assert selected == MODES[agent][-1 if full else int(auto)], (agent, mode, selected)
    elif agent == 'grok':
        assert meta == {'autoMode':auto, 'yoloMode':full}
    elif agent in ('kilo', 'mimo'):
        key = 'KILO_PERMISSION' if agent == 'kilo' else 'MIMOCODE_PERMISSION'
        assert json.loads(env[key]) == {'*':'allow' if full else 'ask'}
