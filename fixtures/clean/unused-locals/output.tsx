import { useSelector } from 'react-redux';

import { formatPrice } from './format';
import { track } from './analytics';

export function Total({ amount }: { amount: number }) {
  const user = useSelector((s: { user: string }) => s.user);
  formatPrice(amount);
  track('total');

  return <span>{amount}</span>;
}
