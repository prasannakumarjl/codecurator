const LIMIT = 2;

const doubled = compute();

function compute() {
  return LIMIT * 2;
}

export function describeLimit() {
  return `limit ${doubled}`;
}
