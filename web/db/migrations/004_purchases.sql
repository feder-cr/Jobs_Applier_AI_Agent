-- Packs. The payment company holds the money and the card; what a payment became is read there and written down here.
CREATE TABLE purchases (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  applications integer NOT NULL CHECK (applications > 0),
  amount_cents integer NOT NULL CHECK (amount_cents > 0),
  status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'paid', 'refunded')),
  -- How many the money that went back had paid for, by a refund or a dispute, and how many of those could be taken off
  -- the balance. The others were used by then. Such a one is taken when it comes back, if it is from before the refund.
  refunded integer NOT NULL DEFAULT 0 CHECK (refunded BETWEEN 0 AND applications),
  taken_back integer NOT NULL DEFAULT 0 CHECK (taken_back BETWEEN 0 AND refunded),
  refunded_at timestamptz,
  checkout_id text UNIQUE,
  payment_id text UNIQUE,
  read_at timestamptz, -- when the payment company was asked for what stands here
  check_at timestamptz DEFAULT now() + interval '2 minutes', -- while it is pending: when to ask what became of it
  created_at timestamptz NOT NULL DEFAULT now(),
  paid_at timestamptz
);
CREATE INDEX purchases_person ON purchases (person_id, created_at DESC);
CREATE INDEX purchases_open ON purchases (check_at) WHERE status = 'pending';
