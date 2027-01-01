#!/bin/bash
# Asks Stripe to tell the server about every subscription change, and saves the key that signs those notices.
# It never shows the key. Run it on the server: sudo /opt/fosfo/new-stripe-hook.sh
set -e
cd /opt/fosfo
URL=https://account.fosfo.tv/v1/stripe
KEY=$(sed -n 's/^LUMBRA_STRIPE=//p' .env)
[ -n "$KEY" ] || { echo "The Stripe key is missing. Run go-live-stripe.sh first."; exit 1; }
# The key goes through stdin so that it is not seen in the process list.
api() { p=$1; shift; printf 'user = "%s:"\n' "$KEY" | curl -s -m 20 -K - "https://api.stripe.com/v1/$p" "$@"; }
OLD=$(api "webhook_endpoints?limit=100" | tr -d '\n ' | grep -oE '"id":"we_[A-Za-z0-9]+"[^}]*' | grep -F "\"url\":\"$URL\"" | grep -oE 'we_[A-Za-z0-9]+' || true)
NEW=$(api webhook_endpoints -d url="$URL" -d api_version=2026-12-16.endive -d "enabled_events[]=customer.subscription.created" -d "enabled_events[]=customer.subscription.updated" -d "enabled_events[]=customer.subscription.deleted" | grep -oE 'whsec_[A-Za-z0-9]+' || true)
[ -n "$NEW" ] || { echo "Stripe did not create the webhook. Nothing has changed."; exit 1; }
umask 077
{ grep -v '^LUMBRA_STRIPE_AVISOS=' .env || true; printf 'LUMBRA_STRIPE_AVISOS=%s\n' "$NEW"; } > .env.new
mv .env.new .env
docker compose up -d >/dev/null 2>&1 || { echo "Saved, but the server did not restart."; exit 1; }
for w in $OLD; do api "webhook_endpoints/$w" -X DELETE >/dev/null; done
echo "Done. Stripe will notify the server of every payment and cancellation."
