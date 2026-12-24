# Restore the user's startup directory before zsh reads .zprofile, .zshrc and .zlogin.
if (( ${+CALA_ORIGINAL_ZDOTDIR} )); then
  export ZDOTDIR=$CALA_ORIGINAL_ZDOTDIR
  unset CALA_ORIGINAL_ZDOTDIR
else
  unset ZDOTDIR
fi
if [[ -r ${ZDOTDIR-$HOME}/.zshenv ]]; then
  builtin source "${ZDOTDIR-$HOME}/.zshenv"
fi

# Keep scrollback paths relative to the prompt that produced them.
_cala_prompt_directory() {
  [[ $PWD == ${_cala_last_directory-} ]] && return 0
  typeset -g _cala_last_directory=$PWD
  builtin printf '\033]1337;CurrentDir=%s\a' "$PWD"
}
precmd_functions+=(_cala_prompt_directory)

# Wait for user plugins and widgets to finish loading before installing the fallback.
_cala_first_prompt() {
  emulate -L zsh
  precmd_functions=(${precmd_functions:#_cala_first_prompt})
  unfunction _cala_first_prompt
  if ! whence imgcat >/dev/null; then
    function imgcat {
      emulate -L zsh
      local file data
      for file in "$@"; do
        data=$(command base64 < "$file") || return 1
        printf '\033]1337;File=inline=1:%s\a\n' "${data//$'\n'/}"
      done
    }
  fi
  [[ -o zle ]] || return 0
  builtin source "${${(%):-%x}:A:h}/completion.zsh"
  (( ${+functions[_zsh_highlight]} || ${+functions[-fast-highlight]} || ${+ZSH_HIGHLIGHT_VERSION} || ${+FAST_HIGHLIGHT} )) && return 0

  typeset -gA ZSH_HIGHLIGHT_STYLES
  : ${ZSH_HIGHLIGHT_STYLES[single-hyphen-option]:=fg=magenta}
  : ${ZSH_HIGHLIGHT_STYLES[double-hyphen-option]:=fg=magenta}
  : ${ZSH_HIGHLIGHT_STYLES[path]:=fg=blue,underline}
  : ${ZSH_HIGHLIGHT_STYLES[commandseparator]:=fg=cyan}
  builtin source "${${(%):-%x}:A:h}/zsh-syntax-highlighting.zsh"
}
precmd_functions+=(_cala_first_prompt)
