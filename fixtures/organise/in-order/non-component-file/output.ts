export const DEFAULT_CURRENCY = 'GBP';

export function FormatPrice(amount: number) {
  const fixed = amount.toFixed(2);
  const symbol = DEFAULT_CURRENCY === 'GBP' ? '£' : '€';
  return `${symbol}${fixed}`;
}

export const toCents = (amount: number) => {
  const cents = Math.round(amount * 100);
  return cents;
};
