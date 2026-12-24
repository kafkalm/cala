# Keep completion values inside ZLE. The UI sends back only the selected row.
typeset -ga _cala_values _cala_branches
typeset -g _cala_buffer _cala_prefix _cala_git_dir _cala_prediction

_cala_accept() {
  emulate -L zsh
  local index=${KEYS[5,6]}
  [[ $BUFFER == $_cala_buffer && -z $RBUFFER && -n ${_cala_values[index]} ]] || return 0
  LBUFFER=$_cala_prefix${_cala_values[index]}
}

_cala_forward() {
  if [[ -n $_cala_prediction && $POSTDISPLAY == $_cala_prediction && -z $RBUFFER ]]; then
    LBUFFER+=$_cala_prediction
    POSTDISPLAY=''
  else
    zle .forward-char
  fi
}

_cala_finish() {
  _cala_buffer=''
  _cala_git_dir=''
  _cala_prediction=''
  _cala_values=()
  builtin printf '\033]633;Cala;\a'
}

_cala_suggest() {
  emulate -L zsh
  setopt extendedglob
  (( PENDING || KEYS_QUEUED_COUNT )) && return 0
  local input=$BUFFER
  [[ -z $RBUFFER && $KEYMAP != vicmd && $CONTEXT == start && $input != *[[:cntrl:]]* ]] || input=''
  [[ $input != $_cala_buffer ]] || return 0
  _cala_buffer=$input
  _cala_values=()
  if (( ! ${+functions[_zsh_autosuggest_start]} )); then
    if [[ -n $_cala_prediction ]]; then
      POSTDISPLAY=''
      region_highlight=("${(@)region_highlight:#*memo=cala}")
      _cala_prediction=''
    fi
    if [[ -n $input && -z $POSTDISPLAY ]]; then
      local previous=${history[(r)${(b)input}?*]}
      if [[ -n $previous && $previous != *[[:cntrl:]]* ]]; then
        _cala_prediction=${previous[$((CURSOR+1)),-1]}
        POSTDISPLAY=$_cala_prediction
        region_highlight+=("$CURSOR ${#previous} fg=8 memo=cala")
      fi
    fi
  fi
  if [[ -z ${input// /} ]]; then
    builtin printf '\033]633;Cala;\a'
    return 0
  fi

  local -a tokens rows options matches
  tokens=("${(@z)input}")
  [[ $input == *' ' && $input != *'\ ' ]] && tokens+=('')
  local raw=$tokens[-1] word=${(Q)tokens[-1]} cmd=$tokens[1] sub=$tokens[2]
  _cala_prefix=${input[1,$(( ${#input} - ${#raw} ))]}
  local kind=file item label detail value
  if (( $#tokens == 1 )) && [[ $word != */* ]]; then
    kind=command
    local pattern="${(b)word}*"
    matches=(${(ok)aliases[(I)$pattern]} ${(ok)builtins[(I)$pattern]} ${(ok)commands[(I)$pattern]})
    matches=("${(@u)matches}")
    if [[ git == "$word"* && -n ${commands[git]} ]]; then
      matches=(git "${(@)matches:#git}")
    fi
  elif [[ $word == -* ]]; then
    kind=option
    case "$cmd $sub" in
      'git commit') options=(
        '-m:Commit message' '-a:Stage tracked changes' '--amend:Replace last commit'
        '--no-edit:Keep commit message' '--signoff:Add sign-off'
      ) ;;
      'git push') options=(
        '--set-upstream:Track remote branch' '--force-with-lease:Check remote before replacing' '--tags:Push all tags'
        '--dry-run:Preview changes'
      ) ;;
      'git checkout'|'git switch') options=(
        '--detach:Detach HEAD' '--track:Track remote branch' '--orphan:Start new history'
      )
      [[ $sub == switch ]] && options+=('-c:Create branch') || options+=('-b:Create branch') ;;
      'git log'|'git diff'|'git show') options=(
        '--stat:Show change statistics' '--name-only:List changed files' '--patch:Show patch'
      )
      [[ $sub == log ]] && options+=('--oneline:One line per commit' '--graph:Draw branch graph' '--all:Include all refs')
      [[ $sub == diff ]] && options+=('--staged:Show staged changes') ;;
      'git status') options=(
        '--short:Compact output' '--branch:Show branch' '--ignored:Include ignored files'
        '--porcelain:Machine-readable output'
      ) ;;
      'git add') options=('--all:Stage all changes' '--patch:Select hunks' '--update:Stage tracked files') ;;
      'ls '*) options=('-a:Include hidden files' '-l:Long format' '-h:Readable sizes' '-t:Sort by time' '-R:List recursively') ;;
      'npm install'|'pnpm add') options=('--save-dev:Development dependency' '--global:Install globally' '--ignore-scripts:Skip scripts') ;;
      'cargo '*) options=(
        '--release:Optimized build' '--locked:Use lockfile' '--offline:Disable network'
        '--workspace:All packages' '--features:Enable features'
      ) ;;
      'rg '*) options=(
        '--hidden:Include hidden files' '--files:List files' '--ignore-case:Ignore case'
        '--fixed-strings:Literal pattern' '--line-number:Show line numbers'
      ) ;;
    esac
    [[ $cmd == (git|cargo|rg|npm|pnpm) ]] && options+=('--help:Show help')
  elif [[ $cmd == (npm|pnpm) && $#tokens == 2 ]]; then
    kind=command
    options=('run:Run a package script' 'install:Install dependencies' 'test:Run tests'
      'start:Start the package' 'publish:Publish a package' 'init:Create package.json'
      'update:Update dependencies' 'remove:Remove a package')
    [[ $cmd == pnpm ]] && options+=('add:Add a dependency')
  elif [[ $cmd == cargo && $#tokens == 2 ]]; then
    kind=command
    options=('build:Compile the package' 'run:Run a binary' 'test:Run tests' 'check:Check for errors'
      'fmt:Format source' 'clippy:Run lints' 'add:Add a dependency' 'doc:Build documentation')
  elif [[ $cmd == git && $#tokens == 2 ]]; then
    kind=git
    options=(
        'status:Show working tree' 'switch:Switch branches' 'checkout:Switch branches or restore files'
        'commit:Record changes' 'add:Stage files' 'diff:Compare changes'
        'log:Show history' 'push:Publish commits' 'pull:Fetch and integrate'
        'fetch:Download refs' 'branch:Manage branches' 'merge:Merge branches'
        'rebase:Replay commits' 'restore:Restore files' 'stash:Save changes'
        'show:Inspect object' 'cherry-pick:Apply a commit' 'check-ignore:Debug ignore rules'
        'cherry:List unmerged commits' 'clone:Copy repository' 'worktree:Manage worktrees'
        'remote:Manage remotes' 'reset:Reset changes' 'tag:Manage tags'
      )
  elif [[ $cmd == git && $sub == (switch|checkout|merge|rebase|diff|show|log|branch) && $#tokens == 3 && $word != ./* ]]; then
    kind=branch
    if [[ $_cala_git_dir != $PWD ]]; then
      _cala_git_dir=$PWD
      _cala_branches=("${(@f)$(command git for-each-ref --format='%(refname:short)' refs/heads refs/remotes 2>/dev/null)}")
    fi
    matches=("${(@M)_cala_branches:#${(b)word}*}")
    [[ -n $matches[1] ]] || matches=()
  fi
  if (( $#options )); then
    matches=("${(@M)options:#${(b)word}*}")
  fi
  if [[ $kind == file || ( $kind == branch && $#matches == 0 && $sub == (checkout|diff|log) ) ]]; then
    kind=file
    local dir=${word%/*} leaf=${word##*/} base=''
    if [[ $word == */* ]]; then
      base=$dir/
      [[ $dir == '~' || $dir == '~/'* ]] && dir=$HOME${dir[2,-1]}
      [[ -n $dir ]] || dir=/
    else
      dir=.
    fi
    if [[ -z $word && $cmd != (cd|ls|cat|mv|cp|rm|open|less|vim|nvim|code|mkdir|touch|git|source) ]]; then
      matches=()
    elif [[ $cmd == cd ]]; then
      matches=("$dir"/"$leaf"*(N/[1,32]))
    else
      matches=("$dir"/"$leaf"*(N[1,32]))
    fi
  fi
  local icon
  for item in "${matches[@]}"; do
    [[ -n $item && $item != *[[:cntrl:]]* ]] || continue
    icon=$kind detail='' label=$item value=${(q)item}
    if (( $#options )); then
      label=${item%%:*} detail=${item#*:} value=$label
    elif [[ $kind == file ]]; then
      label=${item:t}
      if [[ -d $item ]]; then
        icon=folder
        label+=/
      fi
      value=${(q)label}
      [[ -n $base ]] && value=${(q)base}$value
      [[ $base == '~/'* ]] && value=${value#\\}
    fi
    [[ $icon == folder ]] || value+=' '
    [[ $value != "$raw " && $label != *[␟␞]* ]] || continue
    _cala_values+=("$value")
    rows+=("${icon}␟${label}␟${detail}")
    (( $#rows >= 32 )) && break
  done
  builtin printf '\033]633;Cala;%s\a' "${(j:␞:)rows}"
}

autoload -Uz add-zle-hook-widget
add-zle-hook-widget line-pre-redraw _cala_suggest
add-zle-hook-widget line-finish _cala_finish
zle -N _cala_accept
for _cala_index in {01..32}; do
  bindkey "^[[9;${_cala_index}~" _cala_accept
done
unset _cala_index
if (( ! ${+functions[_zsh_autosuggest_start]} )); then
  zle -N _cala_forward
  for _cala_key in '^[[C' '^[OC'; do
    [[ $(bindkey "$_cala_key") == *' forward-char' ]] && bindkey "$_cala_key" _cala_forward
  done
  unset _cala_key
fi
