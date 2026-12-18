export function save(data: string) {
  console.log('saving', data);
  debugger;
  console.log(compute(data));
  console.error('kept: not in the default list');
  return data;
}

function compute(s: string) {
  return s.length;
}
