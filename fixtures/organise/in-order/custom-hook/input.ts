import { useEffect, useMemo, useState } from 'react';

import { useSelector } from 'react-redux';

import { selectOrders } from '../store/selectors';

export function useOrderTotals(storeId: string) {
  const orders = useSelector(selectOrders);

  const [currency, setCurrency] = useState('GBP');

  const total = useMemo(() => orders.reduce((sum, o) => sum + o.amount, 0), [orders]);

  useEffect(() => {
    setCurrency(storeId.startsWith('ie-') ? 'EUR' : 'GBP');
  }, [storeId]);

  const reset = () => setCurrency('GBP');

  return { total, currency, reset };
}
