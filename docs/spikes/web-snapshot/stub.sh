#!/bin/sh
# Prototype: wraps a snapshot (stdin) in a small local page that opens the review
# page with the snapshot compressed into the link, after the #. A browser never
# sends that part of a link to a server.
#
#   sh stub.sh https://example.github.io/review/ < snapshot.txt > open-review.html
#
# Firefox accepts about 1 MB in a link and Chrome about 2 MB. Larger snapshots
# go in as a dropped file.
data=$(gzip -9 -c | base64 -w0 | tr '+/' '-_' | tr -d '=')
printf '<!doctype html><meta charset="utf-8"><title>Opening the review</title><script>location.replace("%s#d=%s")</script>\n' "$1" "$data"
