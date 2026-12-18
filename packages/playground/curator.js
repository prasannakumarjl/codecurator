// Loads curator.wasm (crates/curator_wasm) and calls it. Works in browsers and Node.

/** @param {BufferSource | Response | Promise<Response>} source */
export async function loadCurator(source) {
  const imports = {};
  const { instance } = source instanceof Response || source instanceof Promise
    ? await WebAssembly.instantiateStreaming(source, imports)
    : await WebAssembly.instantiate(source, imports);
  const { memory, curator_alloc, curator_free, curator_run } = instance.exports;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  /**
   * @param {{ path: string, source: string, passes?: 'all' | 'organise' | 'clean', settings?: object }} input
   * @returns {{ changed: boolean, output: string, findings: object[], kind: string | null, outline: string | null, error: string | null }}
   */
  function run(input) {
    const bytes = encoder.encode(JSON.stringify(input));
    const ptr = curator_alloc(bytes.length);
    new Uint8Array(memory.buffer, ptr, bytes.length).set(bytes);
    const out = curator_run(ptr, bytes.length);
    curator_free(ptr, bytes.length);
    const len = new DataView(memory.buffer).getUint32(out, true);
    const text = decoder.decode(new Uint8Array(memory.buffer, out + 4, len));
    curator_free(out, 4 + len);
    return JSON.parse(text);
  }
  return { run };
}

/** Line diff (longest common subsequence): [{ op: ' ' | '-' | '+', line }]. */
export function diffLines(a, b) {
  const x = a.split('\n');
  const y = b.split('\n');
  const n = x.length;
  const m = y.length;
  const lcs = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      lcs[i][j] = x[i] === y[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
    }
  }
  const out = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (x[i] === y[j]) { out.push({ op: ' ', line: x[i] }); i++; j++; }
    else if (lcs[i + 1][j] >= lcs[i][j + 1]) out.push({ op: '-', line: x[i++] });
    else out.push({ op: '+', line: y[j++] });
  }
  while (i < n) out.push({ op: '-', line: x[i++] });
  while (j < m) out.push({ op: '+', line: y[j++] });
  return out;
}
