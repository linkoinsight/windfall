// Random programs: odd arguments for every method, sums of odd values, and whole programs with blocks in blocks.
export function random(seed, many) {
  let s = seed >>> 0;
  const rnd = n => { s = (s + 0x6D2B79F5) >>> 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) % n; };
  const one = a => a[rnd(a.length)], some = (n, f) => Array.from({ length: rnd(n) }, f);
  const said = src => `try { out(${src}); } catch (e) { out(e.name); }`;

  const texts = ['""', '"abc"', '"Hello World"', '"a,b;c"', '"  x "', '"12.5"', '"-3"', '"åÄö"', '"a\\nb"', '"aaa"', '"0"', '"b"', '"1e3"', '"x1y22"'];
  const nums = ["0", "1", "-1", "2.5", "3", "10", "NaN", "Infinity", "-0", "1e21", "0.1", "255", "-2", "1234.5", "4294967296"];
  const lists = ["[]", "[1, 2, 3]", '["b", "a", "c"]', "[3, 10, 1, 2]", "[[1, 2], [3]]", "[null, undefined, 0]", '[1, "1", true]', "[{ n: 2 }, { n: 1 }]", "[NaN, 1]"];
  const things = ["{}", "{ a: 1, b: 2 }", '{ 2: "x", 1: "y", z: null }', "{ a: { b: [1] } }", "new Set([1, 2])", 'new Map([["a", 1]])', "new Date(0)", "/a(b)?/g"];
  const plain = ["true", "false", "null", "undefined"];
  const patterns = ["/a/", "/a/g", "/b|c/", "/(\\w)(\\d)?/g", "/[^a-z]+/gi", "/\\s/", "/^/", "/$/g", "/l+/g", "/(?:)/g", "/o\\b/", "/(?<k>\\w+) /", "/,|;/g"];
  const works = ["x => x", "x => x * 2", "(x, i) => i", "x => String(x)", "x => !x", "() => 1", "(a, b) => a > b ? 1 : -1", "(a, b) => b - a", "(a, b) => a + b", "x => x > 1", "x => [x, x]", "(x, i, all) => all.length + i", "x => x === undefined"];
  const val = () => one([texts, nums, lists, things, plain])[0] && one(one([texts, nums, lists, things, plain]));
  const arg = () => one([val, val, () => one(nums), () => one(texts), () => one(works), () => one(patterns)])();
  const ofText = ["at", "charAt", "charCodeAt", "codePointAt", "concat", "endsWith", "includes", "indexOf", "lastIndexOf", "match", "padEnd", "padStart", "repeat", "replace", "search", "slice", "split", "startsWith", "substr", "substring", "toLowerCase", "toUpperCase", "toString", "trim", "trimEnd", "trimStart", "valueOf"];
  const ofList = ["at", "concat", "copyWithin", "entries", "every", "fill", "filter", "find", "findIndex", "findLast", "findLastIndex", "flat", "flatMap", "forEach", "includes", "indexOf", "join", "keys", "lastIndexOf", "map", "pop", "push", "reduce", "reduceRight", "reverse", "shift", "slice", "some", "sort", "splice", "toReversed", "toSorted", "toSpliced", "toString", "unshift", "values", "with"];
  const ofNum = ["toFixed", "toString", "toPrecision", "toExponential", "valueOf"];
  const ofMath = ["abs", "ceil", "floor", "max", "min", "round", "sign", "trunc", "sqrt", "pow", "clz32", "imul", "fround"];
  const free = ["Number", "String", "Boolean", "parseInt", "parseFloat", "isNaN", "isFinite", "Array.from", "Array.isArray", "Array.of", "Object.keys", "Object.values", "Object.entries", "JSON.stringify", "Number.isInteger", "Number.isNaN", "Number.isFinite", "Object.is", "Array"];

  const call = () => {
    const args = (max, f = arg) => some(max + 1, f).join(", ");
    switch (rnd(15)) {
      // How many times as a text grows without an end is not of interest here.
      case 0: case 1: { const m = one(ofText); return `${one(texts)}.${m}(${["repeat", "padEnd", "padStart"].includes(m) ? [one(["0", "1", "2.5", "3", "10", "NaN", "-1", '"2"', "undefined", "null"]), ...some(2, arg)].join(", ") : args(2)})`; }
      case 2: case 3: { const m = one(ofList); const how = ["every", "filter", "find", "findIndex", "findLast", "findLastIndex", "flatMap", "forEach", "map", "reduce", "reduceRight", "some", "sort", "toSorted"].includes(m); return `(a => [a.${m}(${how ? [one(works), ...some(2, val)].join(", ") : args(3)}), a])(${one(lists)})`; }
      case 4: return `(${one(nums)}).${one(ofNum)}(${args(1, () => one(nums))})`;
      case 5: return `Math.${one(ofMath)}(${args(2, val)})`;
      case 6: return `${one(free)}(${args(2, val)})`;
      case 7: return `${one(patterns)}.${one(["test", "exec"])}(${one(texts)})`;
      case 8: case 9: return sum(3);
      case 10: { const r = rare(2), f = one(["", "g", "i", "gi", "m", "s", "gy", "u"]), t = JSON.stringify(Array.from({ length: rnd(9) }, () => one([..."aabbcAB1 -\n"])).join("")); return one([`${t}.replace(/${r}/${f}, "[$&|$1]")`, `${t}.match(/${r}/${f})`, `${t}.split(/${r}/${f})`, `(r => [r.exec(${t}), r.lastIndex, r.test(${t}), r.lastIndex])(/${r}/${f})`, `[...${t}.matchAll(/${r}/g${f.replace("g", "")})].map(m => [m.index, ...m])`]); }
      case 11: { const n = float(); return one([`(${n}).toFixed(${rnd(12)})`, `(${n}).toPrecision(${1 + rnd(20)})`, `(${n}).toExponential(${rnd(15)})`, `(${n}).toString(${one([2, 8, 16])})`, `(${rnd(1e9) / one([1, 10, 64, 1000])}).toString(${2 + rnd(35)})`, `String(${n})`, `Math.${one(["round", "floor", "ceil", "trunc", "sqrt", "fround"])}(${n})`, `${n} ${one(["+", "-", "*", "/", "%"])} ${float()}`, `parseFloat("${n}x")`, `(${n}).toLocaleString("${one(["en-US", "sv-SE", "de-DE"])}"${rnd(2) ? `, { maximumFractionDigits: ${rnd(5)} }` : ""})`]); }
      case 12: { const d = one([`new Date(${85e10 + rnd(2e9) * 1000})`, `new Date(${1997 + rnd(50)}, ${rnd(14) - 1}, ${rnd(40) - 2}, ${rnd(30)}, ${rnd(70)})`, `new Date("20${10 + rnd(40)}-0${1 + rnd(9)}-${10 + rnd(20)}${one(["", "T10:20", " 07:08:09", "T10:00:00Z", "T01:02:03.456+05:30"])}")`]);
        return one([`${d}.${one(["toISOString()", "getDay()", "getDate()", "getHours()", "getTimezoneOffset()", "toDateString()", "getUTCDay()", "toString()", "toJSON()", "toUTCString()", 'toLocaleDateString("sv-SE")', 'toLocaleString("en-US")', 'toLocaleTimeString("de-DE")'])}`, `(d => (d.set${one(["Month", "Date", "Hours", "Minutes", "UTCDate", "UTCHours", "UTCMonth", "Seconds"])}(${rnd(3) ? 1 + rnd(30) : rnd(70) - 20}${rnd(3) ? "" : ", " + rnd(40)}), d))(${d})`, `${d} - ${d}`]); }
      case 13: { const s = () => `new Set([${some(6, () => one(["1", "2", "3", '"a"', "NaN", "null"])).join(", ")}])`; return one([`${s()}.${one(["union", "intersection", "difference", "symmetricDifference", "isSubsetOf", "isSupersetOf", "isDisjointFrom"])}(${s()})`, `(s => [s.${one(["add", "delete", "has"])}(${one(["1", '"a"', "NaN", "undefined"])}), s, s.size, [...s]])(${s()})`, `(m => (m.set(${one(["1", '"a"', "NaN"])}, 5), m.delete(${one(["1", "2"])}), [...m.keys(), ...m.values(), m.size]))(new Map([[1, "x"], ["a", 2], [2, 3]]))`]); }
      default: { const v = json(3); return one([`JSON.stringify(${v})`, `JSON.stringify(${v}, null, ${one(["2", '"--"', "0", "12"])})`, `JSON.parse(JSON.stringify(${v}))`, `structuredClone(${v})`, `(({ a, ...rest }) => [a, rest])(${v} ?? {})`, `Object.entries(${v} ?? {}).flat()`]); }
    }
  };
  const float = () => one([() => (rnd(2e6) - 1e6) / one([1, 8, 10, 100, 1000, 7]), () => rnd(1e9) * 10 ** (rnd(40) - 25), () => rnd(1000) + 0.5, () => (rnd(1000) + 0.005 * rnd(200)), () => 1 / (1 + rnd(1000))])();
  const json = deep => deep === 0 ? one([() => one(nums), () => one(texts), () => one(plain), () => "new Date(0)", () => String(float())])() : one([() => json(0), () => `[${some(4, () => json(deep - 1)).join(", ")}]`, () => `{ ${["a", "b", '"x y"', "3", "z"].filter(() => rnd(2)).map(k => `${k}: ${json(deep - 1)}`).join(", ")} }`, () => `{ a: ${json(deep - 1)}, "å\\n": ${json(deep - 1)} }`])();
  /** A pattern. */
  const rare = deep => Array.from({ length: 1 + rnd(3) }, () => {
    if (rnd(8) === 0) return one(["\\b", "^", "$", "\\B"]);
    if (deep > 0 && rnd(8) === 0) return `(?${one(["=", "!", "<=", "<!"])}${rare(deep - 1)})`;
    const atom = deep === 0 || rnd(2) ? one(["a", "b", "c", ".", "\\d", "\\w", "[ab]", "[^a]", "\\s", "A", "[a-c1]", "-"]) : one([() => `(${rare(deep - 1)})`, () => `(?:${rare(deep - 1)})`, () => `(${rare(deep - 1)}|${rare(deep - 1)})`, () => `(${rare(0)}|)`])();
    return atom + one(["", "", "", "*", "+", "?", "{1,2}", "*?", "+?", "??", "{2}", "{0,1}"]);
  }).join("");
  const sum = deep => {
    if (deep === 0 || rnd(5) === 0) return `(${val()})`;
    switch (rnd(8)) {
      case 0: return `(${one(["!", "-", "+", "~", "typeof ", "void "])}${sum(deep - 1)})`;
      case 1: return `(${sum(deep - 1)} ? ${sum(deep - 1)} : ${sum(deep - 1)})`;
      case 2: return `(${sum(deep - 1)} ${one(["&&", "||", "??"])} (${sum(deep - 1)}))`;
      case 3: return "`<${" + sum(deep - 1) + "}>`";
      case 4: return `${sum(deep - 1)}?.[${one([one(nums), one(texts), '"length"'])}]`;
      default: return `(${sum(deep - 1)} ${one(["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "&", "|", "^", "<<", ">>", ">>>"])} ${sum(deep - 1)})`;
    }
  };

  /** A program with names a … e for numbers, l for a list, o for an object and t for a text. */
  const program = () => {
    let left = 40, names = 0;
    const num = d => d === 0 ? one(["a", "b", "c", "d", "l.length", "1", "2", "3", "7", "t.length"]) : one([() => num(0), () => `(${num(d - 1)} ${one(["+", "-", "*", "%", "&", "|"])} ${num(d - 1)})`, () => `(l[${num(d - 1)} % 5] ?? ${num(0)})`, () => `(o.${one(["x", "y", "z"])} || ${num(0)})`, () => `f(${num(d - 1)}, ${num(0)})`, () => `Math.abs(${num(d - 1)})`, () => `l.reduce((p, q) => p + q, ${num(0)})`, () => `later(${num(0)})`])();
    const yes = () => one([() => `${num(1)} ${one(["<", ">", "===", "!=", "<=", ">="])} ${num(1)}`, () => `${num(1)} % 2`, () => `!(${num(1)} > 3)`, () => `o.${one(["x", "y", "z"])}`, () => `t.includes("${one(["a", "b", "1"])}")`, () => `${num(0)} > 2 && ${num(0)} < 9`])();
    const block = (n, inLoop, inF) => `{\n${Array.from({ length: 1 + rnd(n) }, () => stmt(n - 1, inLoop, inF)).join("\n")}\n}`;
    const body = (n, inLoop, inF) => rnd(4) ? block(n, inLoop, inF) : stmt(0, inLoop, inF, true);
    const fresh = () => `v${++names}`;
    const stmt = (n, inLoop, inF, bare = false) => {
      if (--left < 0) n = 0;
      const simple = [
        () => `${one(["a", "b", "c", "d"])} ${one(["=", "+=", "-=", "=", "*="])} ${num(1)} % 1000;`, () => `out(${one([num(1), "a, b", "t", "l", "o"])});`, () => `${one(["a", "b", "c", "d"])}${one(["++", "--"])};`, () => `if (l.length < 12) l.push(${num(1)});`, () => `if (t.length < 30) t += ${one(['"a"', '"b"', num(0)])};`,
        () => `o.${one(["x", "y", "z"])} = ${num(1)};`, () => `out(\`\${${num(1)}}-\${t}\`);`, () => `l.${one(["pop()", "shift()", "sort()", "reverse()"])};`, () => `out(l.${one(["map(q => q * a)", "filter(q => q > b)", 'join("-")', "slice(1)"])});`, () => `[a, b] = [b, ${num(0)}];`, () => `out(typeof o.${one(["x", "w"])}, delete o.${one(["x", "y"])});`, () => `out(g(${num(1)}));`,
        ...(inLoop ? [() => `if (${yes()}) break;`, () => `if (${yes()}) continue;`] : []), ...(inF ? [() => `if (${yes()}) return ${num(1)};`] : []), () => rnd(6) ? `out("s");` : `throw new Error("e" + ${num(0)});`, () => rnd(8) ? `out(a);` : "null.boom;",
      ];
      if (!bare && rnd(3) === 0) { const v = fresh(); return `${one(["let", "const", "var"])} ${v} = ${num(2)};\nout(${v});`; }
      if (n <= 0) return one(simple)();
      const i = fresh(), lab = rnd(5) === 0 ? `L${i}: ` : "";
      return one([
        ...simple.slice(0, 5),
        () => `if (${yes()}) ${body(n, inLoop, inF)}`, () => `if (${yes()}) ${block(n, inLoop, inF)} else ${body(n, inLoop, inF)}`, () => `if (${yes()}) ${block(n, inLoop, inF)} else if (${yes()}) ${block(n, inLoop, inF)} else ${block(n, inLoop, inF)}`,
        () => `${lab}for (let ${i} = 0; ${i} < ${1 + rnd(4)}; ${i}++) ${body(n, true, inF)}`, () => `${lab}for (const ${i} of ${one(["l.slice(0, 4)", "[1, 2]", "[...t].slice(0, 3)", "Object.keys(o)"])}) { out(${i}); ${stmt(n - 1, true, inF)} ${lab && rnd(2) ? `for (const z of [1, 2]) { if (z > 1) ${one(["break", "continue"])} L${i}; ${stmt(n - 2, true, inF)} }` : ""} }`,
        () => `for (const ${i} in o) ${block(n, true, inF)}`, () => `let ${i} = 0;\nwhile (${i} < ${1 + rnd(4)}) {\n${i}++;\n${stmt(n - 1, true, inF)}\n${stmt(n - 1, true, inF)}\n}`, () => `let ${i} = 0;\ndo {\n${i}++;\n${stmt(n - 1, true, inF)}\n} while (${i} < ${1 + rnd(3)});`,
        () => `try ${block(n, inLoop, inF)} catch (e) { out(e.name); ${stmt(n - 1, inLoop, inF)} }${rnd(2) ? ` finally ${block(1, false, false)}` : ""}`, () => `try ${block(n, inLoop, inF)} finally ${block(1, false, false)}`,
        () => `switch (${num(1)} % 4) {\n${["case 0:", "case 1:", one(["default:", "case 2:"]), "case 3:"].map(c => `${c}\n${rnd(4) ? stmt(n - 1, inLoop, inF, true) : ""}\n${rnd(3) ? "break;" : ""}`).join("\n")}\n}`,
        () => block(n, inLoop, inF), () => `const ${i} = (p, q = ${num(0)}) => ${rnd(2) ? `p + q + a` : `{\n${stmt(n - 1, false, true)}\nreturn p * q;\n}`};\nout(${i}(${num(1)}), ${i}(1, 2));`, () => `const ${i} = [];\nfor (let j = 0; j < 3; j++) ${i}.push(() => j * a);\nout(${i}.map(h => h()));`,
        () => `const { x: ${i} = 5, ...r${i} } = o;\nout(${i}, r${i});`, () => `function ${i}(p) {\n${stmt(n - 1, false, true)}\nreturn p;\n}\nout(${i}(${num(1)}));`,
      ])();
    };
    const all = Array.from({ length: 2 + rnd(7) }, () => stmt(3, false, false));
    return `let a = ${rnd(9)}, b = ${rnd(5)}, c = ${rnd(20)}, d = 1;\nconst l = [${some(5, () => rnd(9))}], o = { x: ${rnd(3)}, y: ${rnd(9)} };\nlet t = "ab";\nfunction f(p, q) { return (p * 3 + q) % 17; }\nconst g = n => n > 0 ? n % 7 + g(n - 5) : 0;\n${all.join("\n")}\nout(a, b, c, d, l, o, t);\nfunction later(n) { return n - deeper(n); }\nfunction deeper(n) { return n > 1 ? 2 : 1; }\n`;
  };

  const all = [];
  for (let i = 0; i < many; i++) all.push(i % 2 ? { name: `random ${seed}:${i}`, src: program() } : { name: `random ${seed}:${i}`, src: Array.from({ length: 6 }, () => said(call())).join("\n") });
  return all;
}
