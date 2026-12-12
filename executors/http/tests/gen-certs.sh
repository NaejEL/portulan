#!/usr/bin/env bash
# Renews the committed test certificates of executors/http/tests/certs/ (Q16, AC21, AC24).
# They are generated with the `openssl` command line, nothing else, and are valid from 2020
# to 2126, so this is rarely needed. `expired.pem` ended in January 2020.
#
#   bash executors/http/tests/gen-certs.sh
#
# Authorities: "Portulan test CA" (the root file of the tests) and "other-ca.example.test".
# Leaves: server (SAN 127.0.0.1, test CA), server-other-ca (SAN 127.0.0.1, other CA),
# san-example (SAN example.test only, test CA), expired (SAN 127.0.0.1, test CA, expired),
# self-signed (SAN example.test, no CA). Subjects are `example.test` or the CA names.
# The authorities' private keys are discarded: only the leaf keys are kept.
set -euo pipefail

OUT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/certs"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"
cd "$WORK"

FROM=20200101000000Z
UNTIL=21261231235959Z

: >index.txt
echo 01 >serial
cat >ca.cnf <<'EOF'
[ca]
default_ca = local
[local]
database = index.txt
new_certs_dir = .
serial = serial
default_md = sha256
policy = any
unique_subject = no
[any]
commonName = supplied
[authority]
basicConstraints = critical,CA:TRUE
keyUsage = critical,keyCertSign,cRLSign
[server_ip]
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature
extendedKeyUsage = serverAuth
subjectAltName = IP:127.0.0.1
[server_dns]
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature
extendedKeyUsage = serverAuth
subjectAltName = DNS:example.test
EOF

newkey() {
  openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out "$1"
}

# sign <csr> <out.pem> <extensions> <start> <end> [<issuer key> <issuer cert> | selfsign <key>]
sign() {
  local csr=$1 out=$2 ext=$3 start=$4 end=$5
  shift 5
  if [ "$1" = selfsign ]; then
    openssl ca -batch -config ca.cnf -selfsign -keyfile "$2" -in "$csr" -out "$out" \
      -extensions "$ext" -startdate "$start" -enddate "$end" -notext
  else
    openssl ca -batch -config ca.cnf -keyfile "$1" -cert "$2" -in "$csr" -out "$out" \
      -extensions "$ext" -startdate "$start" -enddate "$end" -notext
  fi
}

csr() { # <key> <common name> <out>
  openssl req -new -key "$1" -subj "/CN=$2" -out "$3"
}

authority() { # <name> <common name> <file>
  newkey "$1.key"
  csr "$1.key" "$2" "$1.csr"
  sign "$1.csr" "$3" authority "$FROM" "$UNTIL" selfsign "$1.key"
}

leaf() { # <file stem> <extensions> <end> <issuer key> <issuer cert>
  newkey "$1.key"
  csr "$1.key" example.test "$1.csr"
  sign "$1.csr" "$1.pem" "$2" "$FROM" "$3" "$4" "$5"
  cp "$1.pem" "$OUT/$1.pem"
  cp "$1.key" "$OUT/$1.key"
}

authority ca "Portulan test CA" test-ca.pem
authority other "other-ca.example.test" other-ca.pem
cp test-ca.pem other-ca.pem "$OUT/"

leaf server server_ip "$UNTIL" ca.key test-ca.pem
leaf server-other-ca server_ip "$UNTIL" other.key other-ca.pem
leaf san-example server_dns "$UNTIL" ca.key test-ca.pem
leaf expired server_ip 20200102000000Z ca.key test-ca.pem

newkey self-signed.key
csr self-signed.key example.test self-signed.csr
sign self-signed.csr self-signed.pem server_dns "$FROM" "$UNTIL" selfsign self-signed.key
cp self-signed.pem self-signed.key "$OUT/"

echo "certificates written to $OUT"
