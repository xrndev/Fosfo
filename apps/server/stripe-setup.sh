#!/bin/bash
# Creates the Plus and Family products and prices in Stripe. It can be run again: it only adds what is missing.
# Usage, on the server: sudo bash stripe-setup.sh [file with LUMBRA_STRIPE=key]
set -eu
K=$(sed -n 's/^LUMBRA_STRIPE=//p' "${1:-/opt/fosfo/.env}")
case $K in sk_test_*|rk_test_*) ;; *) [ "${LIVE:-}" = 1 ] || { echo "Not a test key. Set LIVE=1 if you mean it."; exit 1; };; esac
# The key goes through stdin so that it is not seen in the process list.
api() { local p=$1; shift; printf 'user = "%s:"\n' "$K" | curl -s -m 20 -K - "https://api.stripe.com/v1/$p" "$@"; }
id() { grep -m1 -oE "\"id\": \"$1_[A-Za-z0-9_]+\"" | cut -d'"' -f4; }
product() { # id, name, description
  api "products/$1" | grep -q '"object": "product"' && { echo "product $1: already there"; return; }
  # txcd_10103000: software as a service, personal use. Managed Payments needs it to work out the VAT.
  api products -d id="$1" -d name="$2" -d description="$3" -d tax_code=txcd_10103000 -d url=https://fosfo.tv | grep -q '"object": "product"' && echo "product $1: created" || { echo "product $1: FAILED"; exit 1; }
}
price() { # lookup key, product, cents, interval
  [ -n "$(api prices -G -d "lookup_keys[]=$1" -d active=true | id price || true)" ] && { echo "price $1: already there"; return; }
  # The price people see already includes VAT.
  api prices -d lookup_key="$1" -d product="$2" -d unit_amount="$3" -d currency=eur -d "recurring[interval]=$4" -d tax_behavior=inclusive | grep -q '"object": "price"' && echo "price $1: created" || { echo "price $1: FAILED"; exit 1; }
}
product fosfo_plus "Fosfo Plus" "Sync of profiles, library and history between your devices."
product fosfo_family "Fosfo Family" "Fosfo Plus for the whole home, with an account for each person."
price plus_month fosfo_plus 299 month
price plus_year fosfo_plus 2400 year
price family_month fosfo_family 499 month
price family_year fosfo_family 3900 year
# The page where each person cancels, changes the card and sees the invoices.
if [ -n "$(api "billing_portal/configurations?active=true&is_default=true" | grep -m1 -o 'bpc_[A-Za-z0-9]*' || true)" ]; then echo "portal: already there"
else
  api billing_portal/configurations -d "features[subscription_cancel][enabled]=true" -d "features[subscription_cancel][mode]=at_period_end" -d "features[payment_method_update][enabled]=true" -d "features[invoice_history][enabled]=true" \
    -d "business_profile[privacy_policy_url]=https://fosfo.tv/privacy" -d default_return_url=https://fosfo.tv/account | grep -q bpc_ && echo "portal: created" || { echo "portal: FAILED"; exit 1; }
fi
