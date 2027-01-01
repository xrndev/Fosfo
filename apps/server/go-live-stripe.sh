#!/bin/bash
# Moves the server to REAL Stripe payments: saves the live key without showing it, creates products, prices and notices, and checks that a payment page opens.
# It charges nobody: plans stay closed until LUMBRA_PLANES=1. Run it on the server: sudo /opt/fosfo/go-live-stripe.sh
set -e
cd /opt/fosfo
read -rsp "Paste the REAL Stripe secret key (sk_live_ or rk_live_) and press Enter (it is not shown): " KEY; echo
KEY=$(printf %s "$KEY" | tr -d '[:space:]')
if ! [[ $KEY =~ ^[sr]k_live_[A-Za-z0-9_]{20,}$ ]]; then echo "That is not a live secret key (sk_live_ or rk_live_). Nothing has changed."; exit 1; fi
# The key goes through stdin so that it is not seen in the process list.
api() { p=$1; shift; printf 'user = "%s:"\n' "$KEY" | curl -s -m 20 -K - "https://api.stripe.com/v1/$p" "$@"; }
ME=$(api account)
api "prices?limit=1" | grep -q '"object": "list"' || { echo "Stripe does not accept that key or it lacks permissions. Nothing has changed."; exit 1; }
# This server belongs to the Fosfo account, not to any other the owner has.
# A limited key may not read the account, but the key itself carries the account's name.
echo "$ME" | grep -q '"id": "acct_1UsR17QvJzRd3Tyz"' || [[ $KEY == *UsR17QvJzRd3Tyz* ]] || { echo "Could not confirm that the key belongs to the Fosfo account. Nothing has changed."; exit 1; }
if echo "$ME" | grep -q '"object": "account"'; then
echo "$ME" | grep -q '"charges_enabled": true' && echo "Charges: on" || echo "Charges: Stripe does not allow them yet. See the notices in your dashboard."
echo "$ME" | grep -q '"payouts_enabled": true' && echo "Payouts to your bank: on" || echo "Payouts to your bank: not yet. See the notices in your dashboard."
else echo "This key does not show whether charges and payouts are on: check the dashboard."; fi
umask 077
{ grep -v '^LUMBRA_STRIPE=' .env || true; printf 'LUMBRA_STRIPE=%s\n' "$KEY"; } > .env.new
mv .env.new .env
echo "Live key saved."
LIVE=1 bash ./stripe-setup.sh
bash ./new-stripe-hook.sh
# Opens a payment page and closes it at once, to know whether Managed Payments is ready.
PRICE=$(api prices -G -d "lookup_keys[]=plus_year" | grep -m1 -oE 'price_[A-Za-z0-9]+')
R=$(api checkout/sessions -H "stripe-version: 2026-12-16.endive" -d mode=subscription -d "line_items[0][price]=$PRICE" -d "line_items[0][quantity]=1" -d "managed_payments[enabled]=true" -d success_url=https://fosfo.tv/account)
S=$(echo "$R" | grep -m1 -oE 'cs_live_[A-Za-z0-9]+' || true)
if [ -n "$S" ]; then api "checkout/sessions/$S/expire" -X POST >/dev/null; echo "Payment page: works."
else echo "Payment page: fails. Stripe says:"; echo "$R" | grep '"message"'; echo "Finish \"Set up Managed Payments\" in the dashboard and run this again."; exit 1; fi
