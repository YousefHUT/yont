# Files and folders complete by default; session names come from yont itself.
complete -c yont -s s -l session -x -a '(yont --session-names 2>/dev/null)' -d 'Open or create a named session'
complete -c yont -s c -l continue -d 'Reopen the last window'
complete -c yont -l private -d 'Open without writing history or sessions'
complete -c yont -l sessions -f -d 'List saved sessions'
complete -c yont -l setup -f -d 'Add the launcher, right-click menu and completions'
complete -c yont -l setup-remove -f -d 'Remove what --setup added'
complete -c yont -s h -l help -f -d 'Show help'
complete -c yont -s V -l version -f -d 'Show the version'
