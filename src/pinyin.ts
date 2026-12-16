// Display helper: CC-CEDICT stores numbered pinyin ("nu4 fa4", "lu:4"),
// Wiktionary stores tone marks ("nùfà"). Show both the same way, with marks.
// Stored values are never changed (vocab and Anki export keep the original).

const MARKS: Record<string, string> = {
  a: "āáǎà",
  e: "ēéěè",
  i: "īíǐì",
  o: "ōóǒò",
  u: "ūúǔù",
  ü: "ǖǘǚǜ",
};

function markSyllable(syllable: string): string {
  const m = /^([A-Za-zü:]+)([1-5])$/.exec(syllable);
  if (!m) return syllable;
  const body = m[1].replace(/u:/g, "ü").replace(/U:/g, "Ü").replace(/v/g, "ü");
  const tone = Number(m[2]);
  if (tone === 5) return body;
  const lower = body.toLowerCase();
  // Standard placement: a/e take the mark; in "ou" the o does; else the last vowel.
  let idx = lower.indexOf("a");
  if (idx < 0) idx = lower.indexOf("e");
  if (idx < 0 && lower.includes("ou")) idx = lower.indexOf("o");
  if (idx < 0) {
    for (let i = lower.length - 1; i >= 0; i--) {
      if ("iouü".includes(lower[i])) {
        idx = i;
        break;
      }
    }
  }
  if (idx < 0) return body;
  let marked = MARKS[lower[idx]][tone - 1];
  if (body[idx] !== lower[idx]) marked = marked.toUpperCase();
  return body.slice(0, idx) + marked + body.slice(idx + 1);
}

export function displayPinyin(pinyin: string): string {
  return pinyin
    .split(" ")
    .map(markSyllable)
    .join(" ");
}
