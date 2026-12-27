// Find the current retained range or the next one, including seeks backwards.
export function nextKeptTime(time, kept) {
  let low = 0, high = kept.length;
  while (low < high) {
    const middle = (low + high) >>> 1;
    if (kept[middle].end <= time + 1e-6) low = middle + 1;
    else high = middle;
  }
  return low < kept.length ? Math.max(time, kept[low].start) : null;
}
