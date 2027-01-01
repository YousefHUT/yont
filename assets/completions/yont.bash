_yont() {
    local cur=${COMP_WORDS[COMP_CWORD]} prev=${COMP_WORDS[COMP_CWORD-1]} name quote=
    COMPREPLY=()
    if [[ $prev == -s || $prev == --session ]]; then
        case $cur in
            \"* | \'*) quote=${cur:0:1} cur=${cur:1} ;;
            *) cur=${cur//\\/} ;;
        esac
        while IFS=$'\t' read -r name _; do
            [[ $name == "$cur"* ]] || continue
            if [[ -n $quote ]]; then
                COMPREPLY+=("$name")
            else
                COMPREPLY+=("$(printf '%q' "$name")")
            fi
        done < <(yont --session-names 2>/dev/null)
    elif [[ $cur == -* ]]; then
        COMPREPLY=($(compgen -W "--session --continue --private --sessions --setup --setup-remove --help --version" -- "$cur"))
    fi
}
# With no match, bash falls back to file names.
complete -o default -F _yont yont
