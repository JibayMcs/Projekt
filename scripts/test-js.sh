#!/bin/sh
# Lance les tests node:test des paquets (packages/*/test/*.test.ts), s'il y en a.
files=$(ls packages/*/test/*.test.ts 2>/dev/null)
[ -z "$files" ] && { echo "Aucun test JS."; exit 0; }
exec node --test $files
