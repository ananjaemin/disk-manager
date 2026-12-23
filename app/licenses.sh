#!/bin/sh
# Prints the licenses of everything that ends up in the app: its own and those of the Rust code it is built with.
set -eu
cd "$(dirname "$0")/../engine"
sources="${CARGO_HOME:-$HOME/.cargo}/registry/src"
rule() { printf '\n\n%s\n%s\n\n' "================================================================================" "$1"; }

printf 'Disk Manager\n\n'
cat ../LICENSE
rule "The programs below are part of Disk Manager's engine."
# Only what is linked in: build tools and macros are not.
linked="$(cargo tree --locked -e normal,no-proc-macro --prefix none --target all)"
echo "$linked" | awk '{ sub("^v", "", $2); print $1, $2 }' | sort -u | while read -r name version; do
  [ "$name" != disk-manager ] || continue
  folder="$(find "$sources" -maxdepth 2 -type d -name "$name-$version" | head -1)"
  rule "$name $version"
  found=0
  # MIT where there is a choice, and the Unicode license, which comes on top.
  for file in "$folder"/LICENSE-MIT* "$folder"/LICENSE-UNICODE* "$folder"/LICENSE "$folder"/LICENSE.md "$folder"/LICENSE.txt "$folder"/COPYRIGHT; do
    [ -f "$file" ] || continue
    [ "$found" = 0 ] || printf '\n--------\n\n'
    cat "$file"
    found=1
  done
  [ "$found" = 1 ] || { echo "no license text for $name $version" >&2; exit 1; }
done
rule "The Rust standard library"
cat <<'END'
Copyright (c) The Rust Project Contributors

Used under the MIT license, with the same terms as at the top of this file.
https://github.com/rust-lang/rust/blob/main/LICENSE-MIT
END
