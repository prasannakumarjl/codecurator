import { useEffect, useState } from 'react';
import { useSelector } from 'react-redux';

import { formatPrice } from './format';
import { track } from './analytics';

const UNUSED_LIMIT = 10;

function unusedHelper() {
  return 1;
}

export function Total({ amount }: { amount: number }) {
  const [open, setOpen] = useState(false);
  const user = useSelector((s: { user: string }) => s.user);
  const label = formatPrice(amount);
  const shown = amount > 0;
  const id = track('total');

  useEffect(() => {}, [amount]);

  return <span>{amount}</span>;
}
