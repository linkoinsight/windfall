//# numbers and their texts
[0.1 + 0.2, 1 / 3, 100, 1e21, 1e-7, 123456789012345680000, 1.5e300, -0, 5e-324, 0.000001, 1e20]
[String(1e21), String(-1e-7), String(123e-20), `${0.1 * 3}`, "" + 1.0, "" + -0, String(1.7976931348623157e308)]
[(1.005).toFixed(2), (1.45).toFixed(1), (8.345).toFixed(2), (0.5).toFixed(0), (1.5).toFixed(0), (2.5).toFixed(0), (-2.5).toFixed(0), (1e21).toFixed(2), (0).toFixed(2), (-0.0001).toFixed(2)]
[(10.235).toFixed(2), (1.255).toFixed(2), (1234.5678).toFixed(1), (0.000001).toFixed(7), (123.456).toFixed(10), (1.1).toFixed(20), (99.995).toFixed(2), (999.995).toFixed(2)]
[(1234.5678).toPrecision(6), (0.00001).toPrecision(1), (123456).toPrecision(2), (1.25).toPrecision(2), (2.5).toPrecision(1), (0).toPrecision(3), (1e21).toPrecision(3), (0.000123).toPrecision(2), (99.99).toPrecision(3)]
[(12345).toExponential(), (12345).toExponential(2), (0.00015).toExponential(1), (0).toExponential(2), (2.5).toExponential(0), (-1.25).toExponential(1)]
[(255).toString(16), (255).toString(2), (-255).toString(36), (0.5).toString(2), (0.1).toString(3), (3.7).toString(8), (123.456).toString(36), (0.1).toString(16), (2 ** 60).toString(16)]
[parseInt("42px"), parseInt("  -17.9"), parseInt("0x1F"), parseInt("101", 2), parseInt("zz", 36), parseInt(""), parseInt("abc"), parseInt("12", 1), parseInt("10", -1), parseInt(null), parseInt("9007199254740993"), parseInt(0.0000005), parseInt("1e3")]
[parseFloat("3.14abc"), parseFloat(".5."), parseFloat("-.5e-2x"), parseFloat("e5"), parseFloat("  7 "), parseFloat("Infinity!"), parseFloat("-"), parseFloat("1e"), parseFloat("1e+"), parseFloat("."), parseFloat("0x10")]
[Number(""), Number(" 12 "), Number("12px"), Number("1e3"), Number("0b101"), Number("0o17"), Number("0xff"), Number(null), Number(undefined), Number(true), Number([]), Number([5]), Number([1, 2]), Number({}), Number("1_000"), Number("+5"), Number("--5"), Number("."), Number("5."), Number(".5"), Number("Infinity"), Number("infinity"), Number(new Date(5))]
[+"7", +"", +" \n", +[], +"abc", -"3", +true, +null, +undefined, -[], +"1,5"]
[7 % 3, -7 % 3, 7 % -3, 5.5 % 2, 5 % 0, -0 % 5, 1e17 % 7, 0 % 5, -4 % 2]
[2 ** 10, 2 ** -1, (-2) ** 2, 2 ** 0.5, 0 ** 0, NaN ** 0, 1 ** Infinity, 10 ** 2, 10 ** -2, 2 ** 3 ** 2]
[1 / 0, -1 / 0, 0 / 0, 1 / -0, Infinity - Infinity, Infinity * 0, -Infinity]
[5 & 3, 5 | 3, 5 ^ 3, ~5, 1 << 31, 1 << 32, -1 >>> 0, -1 >> 1, -5 >>> 28, 2 ** 32 | 0, 2 ** 31 | 0, 1.9 | 0, -1.9 | 0, NaN | 0, "7" & 3, 1e20 | 0]
[Math.round(2.5), Math.round(-2.5), Math.round(0.49999999999999994), Math.round(-0.2), Math.round(1.4999), Math.round(1e20), Math.round(NaN), Math.round("3.6"), Math.round(-1.5)]
[Math.max(), Math.min(), Math.max(1, "5", 3), Math.max(1, NaN), Math.min(1, undefined), Math.max(null, -1), Math.max([2], 1), Math.min(...[3, 1, 2]), Math.max(-0, 0), Math.min(0, -0)]
[Math.floor(-1.5), Math.ceil(-1.5), Math.trunc(-1.5), Math.sign(-3), Math.sign("0"), Math.abs(-5.5), Math.abs("-3"), Math.abs(null), Math.abs(), Math.floor("7.9"), Math.sqrt(-1), Math.cbrt(27)]
[Math.hypot(3, 4), Math.hypot(), Math.hypot(1, 2, 3), Math.hypot(1e200, 1e200), Math.log(Math.E), Math.log10(1000), Math.log2(8), Math.exp(0), Math.atan2(1, 1), Math.pow(2, 8), Math.clz32(1), Math.imul(3, 4), Math.fround(5.5)]
[Math.sin(0), Math.cos(0), Math.tan(0), Math.asin(1), Math.acos(1), Math.atan(1), Math.sinh(0), Math.cosh(0), Math.tanh(1), Math.log1p(0), Math.expm1(0)]
[Number.isInteger(5), Number.isInteger(5.0), Number.isInteger("5"), Number.isInteger(5.5), Number.isSafeInteger(2 ** 53), Number.isFinite("5"), isFinite("5"), isNaN("x"), Number.isNaN("x"), isNaN(undefined), isNaN(null), isNaN("")]
[Number.MAX_SAFE_INTEGER, Number.MIN_SAFE_INTEGER, Number.EPSILON, Number.MAX_VALUE, Number.MIN_VALUE, Math.PI, Math.E, Math.SQRT2, Math.LN2, Math.LN10]
[0.1 + 0.7, 1.1 * 3, 4.35 * 100, 1.15.toFixed(1), 0.1 * 0.1, 9.95 * 10, 1.005 * 1000, 33.33 * 3, 1e3, 1e5, 12e-1]
[Math.round(1.005 * 100) / 100, Math.round(12.345 * 100) / 100, +(12.3456).toFixed(2), Number((0.1 + 0.2).toFixed(10))]
[1_000_000, 0xff, 0b1010, 0o17, .5, 5., 1e3, 0xDEADBEEF, 0XAB, 0B1]
[(25).toString().padStart(5, "0"), (1.5).toString(), (5).valueOf(), (1e21 + 1).toString(), (-1.5).toString(2)]
[typeof 1, typeof "a", typeof undefined, typeof null, typeof {}, typeof [], typeof (() => 1), typeof NaN, typeof true, typeof new Date(), typeof /a/, typeof nope, typeof Math, typeof Math.max, typeof parseInt]
//# comparing
[1 < 2, "a" < "b", "B" < "a", "10" < "9", 10 < 9, "10" < 9, "a" < 1, null < 1, undefined < 1, null >= 0, undefined == 0, NaN < NaN, "" < "a", [2] > 1, [10] > 9, "10" > "9", [10] < [9]]
[1 == "1", 0 == "", null == 0, null == undefined, NaN == NaN, "a" == "a", [1] == 1, [1, 2] == "1,2", ({}) == "[object Object]", true == 1, true == "1", "true" == true, [] == false, [] == "", [0] == false, null == false, undefined == null]
[1 === 1.0, "a" === "a", null === undefined, [] === [], NaN !== NaN, 0 === -0]
[!!"", !!"0", !!0, !!NaN, !![], !!{}, !!null, !!-1, !!" ", !!Infinity]
[1 || 2, 0 || "x", "" ?? "d", null ?? "d", undefined ?? null ?? 3, 0 && 5, 1 && 5, null && x, "a" && "b", 0 ?? 7]
[[1, 2] + "", [] + [], [] + {}, [1] + 1, "5" - 2, "5" + 2, 5 + null, 5 + undefined, "5" * "2", true + true, [] - 1, null + 1, "a" - 1, 1 + "2" + 3, 1 + 2 + "3", {} + "x"]
[new Date(2020, 0, 1) < new Date(2021, 0, 1), new Date(5) == 5, new Date(5) - new Date(3), new Date(5) > 4, +new Date(9), new Date(7) >= new Date(7)]
[Object.is(NaN, NaN), Object.is(0, -0), Object.is("a", "a"), Object.is({}, {})]
["b" > "a" ? "yes" : "no", 1 < 2 < 3, 3 > 2 > 1, !1 + 1, -"5" + 1, +!0, 1 - -1, 2 + +"3", !"a" == false]
["a" in { a: 1 }, 0 in [5], 1 in [5], "length" in [], "x" in { a: undefined }, "a" in { a: undefined }]
[[] instanceof Array, new Date() instanceof Date, new Map() instanceof Map, /a/ instanceof RegExp, new Error() instanceof Error, new TypeError() instanceof TypeError, new TypeError() instanceof Error, new Error() instanceof TypeError, ({}) instanceof Object, (() => 1) instanceof Function, 5 instanceof Number]
//# texts
["abc".at(-1), "abc".at(5), "abc".at(), "abc".at("1"), "abc"[0], "abc"[5], "abc"[-1], "abc".charAt(1), "abc".charAt(-1), "abc".charAt(9), "abc".charAt(), "abc".charAt(1.9)]
["abc".charCodeAt(0), "abc".charCodeAt(9), "abc".charCodeAt(-1), "abc".codePointAt(1), "abc".codePointAt(9), "å".charCodeAt(0), String.fromCharCode(72, 105), String.fromCodePoint(229), String.fromCharCode()]
["Hello".slice(1), "Hello".slice(-3), "Hello".slice(1, -1), "Hello".slice(3, 1), "Hello".slice(-3, -1), "Hello".slice(), "Hello".slice(NaN), "Hello".slice(0, undefined), "Hello".slice("1", "3"), "Hello".slice(1.7), "Hello".slice(-99), "Hello".slice(99), "Hello".slice(null, 2)]
["Hello".substring(1, 3), "Hello".substring(3, 1), "Hello".substring(-1, 2), "Hello".substring(2), "Hello".substring(NaN, 2), "Hello".substring(2, NaN), "Hello".substring(9), "Hello".substring(1, undefined), "Hello".substring()]
["Hello".substr(1, 2), "Hello".substr(-3), "Hello".substr(-3, 2), "Hello".substr(1), "Hello".substr(1, 0), "Hello".substr(1, -1), "Hello".substr(9), "Hello".substr(0, undefined), "Hello".substr(0, null)]
["banana".indexOf("a"), "banana".indexOf("a", 2), "banana".indexOf("a", -5), "banana".indexOf("x"), "banana".indexOf(""), "banana".indexOf("", 3), "banana".indexOf("", 99), "banana".indexOf("na", 3), "banana".indexOf(), "5 undefined".indexOf(), "a1b".indexOf(1)]
["banana".lastIndexOf("a"), "banana".lastIndexOf("a", 4), "banana".lastIndexOf("a", 0), "banana".lastIndexOf("na", -1), "banana".lastIndexOf("b", -1), "banana".lastIndexOf(""), "banana".lastIndexOf("", 2), "banana".lastIndexOf("an", 2), "banana".lastIndexOf("a", undefined), "banana".lastIndexOf("a", NaN), "aaa".lastIndexOf("aa", 1), "åäö".lastIndexOf("ä", 1)]
["abc".includes("b"), "abc".includes("b", 2), "abc".includes(""), "abc".includes("", 9), "null".includes(null), "abc".startsWith("a"), "abc".startsWith("b", 1), "abc".startsWith(""), "abc".endsWith("c"), "abc".endsWith("b", 2), "abc".endsWith("", 0), "abc".endsWith("abcd"), "abc".startsWith("c", -5), "a5".endsWith(5)]
["abc".padStart(6), "abc".padStart(6, "12"), "abc".padEnd(6, "12"), "abc".padEnd(2), "abc".padStart(5, ""), "abc".padEnd(5, undefined), "abc".padStart(8, "xyz"), "5".padStart(3, 0), "a".padEnd("4", "-"), "a".padStart(NaN, "x"), "abc".padEnd(5, null)]
["ab".repeat(3), "ab".repeat(0), "ab".repeat("2"), "ab".repeat(1.9), "".repeat(5), "-".repeat(10), "ab".repeat()]
["a,b,,c".split(","), "abc".split(""), "abc".split(), "".split(","), "".split(""), "a b  c".split(" "), "a,b,c".split(",", 2), "a,b".split(",", 0), "a,b,c".split(",", -1), "abc".split("abc"), "abc".split("b", 1), "a1b2".split(1), "anullb".split(null), "a,b".split(",", undefined), "aXbxc".split("x")]
["a1b22c".split(/\d+/), "a1b22c".split(/(\d+)/), "abc".split(/(?:)/), "a, b ,c".split(/\s*,\s*/), "  a b ".split(/\s+/), "".split(/,/), "".split(/(?:)/), "abc".split(/b/, 1), "a1b2c3".split(/\d/, 2), "aBc".split(/b/i), "a\nb\r\nc".split(/\r?\n/), "ab".split(/(x)?/), "2026-12-30".split(/-/)]
["x-y-z".replace("-", "+"), "x-y-z".replaceAll("-", "+"), "x-y-z".replace(/-/g, "+"), "aaa".replace("a", "$&b"), "abc".replace("b", "[$`|$'|$$|$1]"), "abc".replace(/(b)/, "<$1$1>"), "abc".replace(/(b)/, "$2$01$10"), "abc".replace("x", "y"), "abc".replace("", "_"), "abc".replaceAll("", "_"), "abc".replace("b"), "a.b".replace(".", ""), "a.b.c".replace(/\./g, "")]
["abc".replace("b", (m, i, s) => m + i + s), "a1b2".replace(/\d/g, d => d * 2), "a-b".replace(/(\w)-(\w)/, (m, a, b, i, s) => [m, a, b, i, s].join("|")), "John Smith".replace(/(?<f>\w+) (?<l>\w+)/, "$<l>, $<f>"), "ab".replace(/(?<x>a)/, (...a) => JSON.stringify(a.at(-1))), "aa".replace(/a/g, () => "$&"), "x".replace("x", () => undefined), "x".replace("x", () => null)]
["  a b\t\n".trim(), " a ".trimStart(), " a ".trimEnd(), "\u00a0a\ufeff".trim(), "\u200ba".trim().length, "a".trim(), "   ".trim()]
["ÅÄÖ".toLowerCase(), "straße".toUpperCase(), "ΑΣ".toLowerCase(), "éàü".toUpperCase(), "Hello World".toLowerCase(), "ŉ".toUpperCase()]
["abc".concat("d", 5, null), "abc".concat(), "abc".length, "".length, "åäö".length, "a\u0308".length, "abc".toString(), "abc".valueOf()]
["Crème Brûlée".normalize("NFD").replace(/[\u0300-\u036f]/g, ""), "a\u030a".normalize() === "å", "ﬁ".normalize("NFKC"), "å".normalize("NFD").length]
["a-b_c d".split(/[-_ ]/).map((w, i) => i ? w[0].toUpperCase() + w.slice(1) : w).join(""), "helloWorldFoo".replace(/([A-Z])/g, " $1").toLowerCase(), "Hello World".replace(/\b\w/g, c => c.toLowerCase())]
["hello world".replace(/\b\w/g, c => c.toUpperCase()), "the quick brown".split(" ").map(w => w[0].toUpperCase() + w.slice(1)).join(" "), "abc".split("").reverse().join(""), [..."hello"].filter((c, i, a) => a.indexOf(c) === i).join("")]
["a\tb\\n\"'`$", 'it\'s', "\x41\u0042\u{43}", "\0".length, "\v\f\b".length, '\q', `a\`b${"$"}{}`]
[encodeURIComponent("å &/?=#+'()*!~"), encodeURI("http://a.b/å c?x=1&y=ö#z"), decodeURIComponent("%C3%A5%20b"), decodeURI("%2F%20%C3%A5"), encodeURIComponent(null)]
[btoa("hello"), atob("aGVsbG8="), btoa(""), atob(""), btoa("a"), btoa("ab"), atob("YQ")]
["10" + 5, "10" - 5, "3" * "4", "a" + null, "a" + undefined, "a" + true, "a" + [1, [2, 3]], "a" + {}, "a" + 1.50, `${[]}`, `${{}}`, `${null}`, `${[null, undefined, 1]}`]
["b".localeCompare("a"), "a".localeCompare("b"), "a".localeCompare("a"), "a".localeCompare("B"), "A".localeCompare("a"), "a".localeCompare("A"), "résumé".localeCompare("resume"), "a".localeCompare("á"), "10".localeCompare("9"), "item 10".localeCompare("item 9", undefined, { numeric: true })]
["a".localeCompare("A", undefined, { sensitivity: "base" }), "a".localeCompare("á", undefined, { sensitivity: "base" }), "a".localeCompare("á", "en", { sensitivity: "accent" }), "a".localeCompare("A", "en", { sensitivity: "accent" })]
["ö".localeCompare("z", "sv"), "ö".localeCompare("z", "de"), "å".localeCompare("ä", "sv"), "_a".localeCompare("a", "en"), "1".localeCompare("a", "en"), "".localeCompare("a", "en"), "Zebra".localeCompare("apple", "en"), "file.txt".localeCompare("file1.txt", "en")]
["co-op".localeCompare("coop", "en"), "a b".localeCompare("ab", "en"), "a-b".localeCompare("a_b", "en"), "a'b".localeCompare("ab", "en")]
["zebra", "Apple", "apple", "Äpple", "öl", "ost", "10", "9", "a-b", "ab", "a b", "_x", "É", "e", "f"].sort((a, b) => a.localeCompare(b, "sv"))
["zebra", "Apple", "apple", "Äpple", "öl", "ost", "10", "9", "a-b", "ab", "a b", "_x", "É", "e", "f", "(a)", "#1", "~", "$5", "A1", "a.b", "a,b"].sort((a, b) => a.localeCompare(b, "en"))
["file10", "file9", "File1", "file 2", "file-3", "file01"].sort(new Intl.Collator("en", { numeric: true, sensitivity: "base" }).compare)
//# patterns
[/a/.test("cat"), /^a/.test("cat"), /T$/i.test("cat"), /a.c/.test("a\nc"), /a.c/s.test("a\nc"), /^b/m.test("a\nb"), /\d{3}/.test("12"), /[^a-z]/.test("abc"), /(?:)/.test("")]
["2026-12-30".match(/(\d+)-(\d+)-(\d+)/).slice(1), "abc".match(/x/), "a1b2".match(/\d/g), "abc".match(/x/g), "abc".match("b").index, "abc".match(/(x)?b/), "a.b".match(".")[0], "abc".match().length]
["price: $12.50".match(/\$(\d+(?:\.\d+)?)/)[1], "a@b.se, c@d.com".match(/[\w.]+@[\w.]+\.\w+/g), "key=value".match(/^(\w+)=(.*)$/).slice(1), "Total: 1 234,50 kr".match(/[\d\s]+,\d{2}/)[0].trim()]
[..."a1b22c333".matchAll(/([a-z])(\d+)/g)].map(m => [m[0], m[1], m[2], m.index])
[..."x=1;y=2".matchAll(/(?<k>\w)=(?<v>\d)/g)].map(({ groups: { k, v }, index }) => k + v + index)
[(m => [m.index, m.input, m.groups, m.length])("xaby".match(/a(b)/)), (m => m.groups.y)("in 2026".match(/(?<y>\d{4})/)), Object.keys("ab".match(/(?<p>a)(?<q>b)/).groups)]
["Invoice 42".search(/\d/), "abc".search("c"), "abc".search(/x/), "abc".search()]
[/(\w+)\s\1/.test("hello hello"), /(?<=\$)\d+/.exec("cost $42")[0], /(?<!\$)\b\d+/.exec("$42 17")[0], /\d+(?= kr)/.exec("5 eur 7 kr")[0], /\d+(?! kr)/.exec("5 kr 7 eur")[0], /(a|ab)(c|bcd)(d*)/.exec("abcd")]
[/a/gi.flags, /a/gi.source, String(/a\/b/g), new RegExp("a/b").source, new RegExp("a+", "g").toString(), new RegExp(/x/g, "i").flags, RegExp("\\d").test("5"), /a/g.global, /a/.global, /a/y.sticky, /a/i.ignoreCase, new RegExp("").source]
[/[\u00e5\u00e4\u00f6]/i.test("Å"), /^\p{L}+$/u.test("Åsa"), /\p{Lu}/u.test("åS"), /[\p{L}\d]+/u.exec("--åb1--")[0], /\w/.test("å"), /\bå/.test("på"), /[A-z]/.test("_")]
["a.b*c".replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "tel: 08-123 45 67".replace(/\D/g, ""), "a  b   c".replace(/\s+/g, " "), "abcabc".replace(/b(?=c)/g, "X"), "2026-12-30".replace(/(\d+)-(\d+)-(\d+)/, "$3/$2/$1")]
["1234567.891".replace(/\B(?=(\d{3})+(?!\d))/g, ","), "1234567".replace(/\B(?=(\d{3})+(?!\d))/g, " "), "aaa".replace(/a*?/g, "b"), "aaa".replace(/a*/g, "b"), "abc".replace(/x*/g, "-"), "abc".replace(/$/, "!"), "a\nb".replace(/^/gm, "> ")]
[/^[\w.+-]+@[\w-]+\.[\w.]+$/.test("a.b+c@d-e.co.uk"), /^(?:\+46|0)\s?7\d/.test("+46 70"), /^\d{6}-\d{4}$/.test("900101-1234"), /[a-z]{2,}?/.exec("abcd")[0], /a{2}/.exec("aaa")[0], /a{2,}/.exec("aaaa")[0], /a{0}/.exec("a")[0]]
[/[\]]/.test("]"), /[^]/.test("\n"), /[]/.test("a"), /\//.test("/"), /[/]/.test("/"), /\u0041/.test("A"), /\x41/.test("A"), /\cJ/.test("\n"), /[\b]/.test("\b"), /a|/.exec("b")[0], /(?:a|b)+/.exec("abba")[0], /(a)|(b)/.exec("b")]
[/((a)|b)*/.exec("ab"), /(z)((a+)?(b+)?(c))*/.exec("zaacbbbcac"), /(?:(a)|(b))+/.exec("ab"), /(a*)*/.exec("b"), /(?=(a+))/.exec("baaabac"), /(?!foo)...$/.exec("foobar")[0], /(?<a>.)(?<b>.)/.exec("xy").groups.b]
["ſ".match(/s/i), "K".match(/k/i), "ß".match(/SS/i), "ÀÉ".replace(/[à-é]/gi, "_")]
//# lists
[[3, 1, 2].sort(), [10, 9, 1].sort(), ["b", "a", "C"].sort(), [3, undefined, 1].sort(), [true, false].sort(), [[2], [1]].sort(), [3, 1, 2].sort((a, b) => b - a), [null, "a", undefined, "z"].sort(), [-1, -2, 5].sort()]
[[1, 2, 3].indexOf(2), [1, 2, 3].indexOf(4), [1, 2, 1].lastIndexOf(1), [NaN].indexOf(NaN), [NaN].includes(NaN), [1, 2, 3].indexOf(3, -1), [1, 2, 3].indexOf(1, -1), [1, 2, 1].lastIndexOf(1, 1), [1, 2, 1].lastIndexOf(1, -2), [1, 2].includes("1"), [1, 2, 3].includes(1, 1), [undefined].includes()]
[[1, 2, 3].at(-1), [1, 2, 3].at(5), [].at(0), [1, 2, 3].slice(-2), [1, 2, 3].slice(1, 2), [1, 2, 3].slice(), [1, 2, 3].slice(5), [1, 2, 3].slice(0, -1), [1, 2, 3].slice(NaN), [1, 2, 3].slice(undefined, 2)]
[(a => [a.splice(1, 1), a])([1, 2, 3]), (a => [a.splice(-1), a])([1, 2, 3]), (a => [a.splice(1, 0, "x", "y"), a])([1, 2]), (a => [a.splice(), a])([1, 2]), (a => [a.splice(undefined), a])([1, 2]), (a => [a.splice(0, 99), a])([1, 2]), (a => [a.splice(1, -5, 9), a])([1, 2])]
[[1, [2, [3, [4]]]].flat(), [1, [2, [3, [4]]]].flat(2), [1, [2, [3, [4]]]].flat(Infinity), [[], [[]]].flat(), [1, 2].flatMap(x => [x, [x * 2]]), [[1], [2]].flatMap(x => x), [1, [2]].flat(0)]
[[1, 2, 3].join(), [1, 2, 3].join(""), [1, null, undefined, 2].join("-"), [].join(), [[1, 2], [3]].join(";"), [1, 2].join(undefined), [1, 2].join(null), [1.5, true].join(" ")]
[[1, 2, 3].reduce((a, b) => a + b), [1, 2, 3].reduce((a, b) => a + b, ""), [[1, 2], [3]].reduceRight((a, b) => a.concat(b)), [].reduce((a, b) => a, 7), [5].reduce(() => 1), [1, 2, 3].reduce((a, x, i, all) => a + i * all.length, 0)]
[[1, 2, 3, 4].find(x => x > 2), [1].find(x => x > 2), [1, 2, 3].findIndex(x => x == 3), [1, 2, 3].findLast(x => x < 3), [1, 2, 3].findLastIndex(x => x > 5), [1, 2, 3].some(x => x > 2), [].some(x => 1), [].every(x => 0), [1, 2].every(x => x)]
[[1, 2, 3].fill(0), [1, 2, 3].fill(9, 1), [1, 2, 3].fill(9, -1), [1, 2, 3].fill(9, 0, 1), Array(3).fill().map((_, i) => i), new Array(2).fill([]).length, Array.from({ length: 3 }, (_, i) => i * i), Array.from("abc"), Array.from(new Set([1, 1, 2])), Array.of(7, 8), Array.from([1, 2], x => x + 1), Array.from({ length: 2 })]
[[1, 2, 3].reverse(), [1, 2, 3].toReversed(), [3, 1, 2].toSorted(), [1, 2, 3].with(1, 9), [1, 2, 3].with(-1, 9), [1, 2, 3].toSpliced(0, 1), [1, 2, 3, 4, 5].copyWithin(0, 3), [1, 2, 3].concat(4, [5, [6]]), [].concat("a", ["b"])]
[[1, 2].push(3), [1, 2].pop(), [].pop(), [1, 2].shift(), [].shift(), [1, 2].unshift(0, 5), [1, 2, 3].length, [, 1].length, [1, 2, 3].map(String), ["1", "2", "3"].map(Number), ["1", "2", "3"].map(parseInt), ["a", "", 0, null].filter(Boolean)]
[[...[1, 2], ...[3]], [..."ab"], [...new Set([1, 2])], [...new Map([[1, 2]])], [...[1, 2].entries()], [...[1, 2].keys()], [...["a"].values()], [...Array(2)]]
[[1, 2, 3].map((x, i, a) => a.length - i), [1, 2].forEach(x => x), Array.isArray([]), Array.isArray("a"), Array.isArray({ length: 0 }), Array(2).length, Array("3"), Array(1, 2), [1, 2, 3].toString(), String([1, [2, 3]]), [1, 2] + [3]]
[[5, 25, 100, 1].sort(), [5, 25, 100, 1].sort((a, b) => a - b), ["é", "e", "z", "a"].sort(), ["a10", "a9", "a1"].sort(), [0.5, -1, "3", 2].sort(), [[1, "b"], [1, "a"]].sort()]
[{ n: "b", v: 1 }, { n: "a", v: 1 }, { n: "c", v: 0 }].sort((a, b) => a.v - b.v || a.n.localeCompare(b.n)).map(x => x.n)
[[1, 2, 3, 4, 5].filter((x, i) => i % 2 == 0), [3, 3, 1].filter((x, i, a) => a.indexOf(x) === i), Object.keys([4, 5]), Object.entries(["a"]), Object.values("ab")]
//# objects
[Object.keys({ b: 1, a: 2, 1: 3, 0: 4 }), Object.values({ a: 1 }), Object.entries({ a: 1, b: [2] }), Object.keys("ab"), Object.assign({ a: 1 }, { b: 2 }, null, { a: 3 }), Object.fromEntries([["a", 1], ["b", 2]]), Object.fromEntries(new Map([["x", 1]]))]
[{ a: 1, a: 2 }, { ...{ a: 1, b: 2 }, b: 3 }, { b: 3, ...{ a: 1, b: 2 } }, { ..."hi" }, { ...[1, 2] }, { ...null }, { ["a" + 1]: 5 }, { "x y": 1 }, { 1.5: 2 }, { a() { return 1 } }.a()]
[({ a: { b: 1 } })?.a?.b, ({})?.a?.b, ({}).a?.b.c.d, null?.x, undefined?.[0], ({ f: () => 5 }).f?.(), ({}).f?.(), [1]?.[0], ({ a: null }).a?.b ?? "none"]
[({ a: 1 }).hasOwnProperty("a"), Object.hasOwn({ a: 1 }, "b"), delete { a: 1 }.a, (o => (delete o.a, o))({ a: 1, b: 2 }), JSON.stringify(Object.freeze({ a: 1 })), ({}).toString(), ({ a: 1 }).valueOf()]
[Object.groupBy([1, 2, 3, 4], x => x % 2 ? "odd" : "even"), [...Map.groupBy([1, 2, 3], x => x > 1)], Object.entries({ x: 1, y: 2 }).map(([k, v]) => `${k}=${v}`).join("&")]
[(({ a, ...r }) => r)({ a: 1, b: 2, c: 3 }), (([a, , b = 5]) => [a, b])([1, 2]), (({ a: { b: [c] } }) => c)({ a: { b: [9] } }), ((a, { b = 2 } = {}) => a + b)(1), ((...a) => a.length)(1, 2, 3), (({ length }) => length)("four")]
//# Set and Map
[new Set([3, 1, 3]).size, [...new Set("hello")].join(""), new Set([1]).has(1), new Set([NaN]).has(NaN), new Set([1]).has("1"), new Set().add(1).add(2).size, new Set([1, 2]).delete(1), new Set([0]).has(-0)]
[new Map([["a", 1]]).get("a"), new Map().get("x"), new Map([["a", 1]]).set("a", 2).get("a"), new Map([[1, "x"], [2, "y"]]).size, [...new Map([[1, 2], [3, 4]]).values()], [...new Map([[{}, 1]]).keys()], new Map([[NaN, 1]]).get(NaN)]
[...new Set([1, 2, 3]).union(new Set([3, 4]))].concat([...new Set([1, 2, 3]).intersection(new Set([3, 2]))], [...new Set([1, 2, 3]).difference(new Set([1]))], [...new Set([1, 2]).symmetricDifference(new Set([2, 3]))])
[new Set([1]).isSubsetOf(new Set([1, 2])), new Set([1, 2]).isSupersetOf(new Set([1])), new Set([1]).isDisjointFrom(new Set([2])), new Set([[1, 2]].map(String)).has("1,2")]
[...new Map(Object.entries({ b: 2, a: 1 }))].sort((x, y) => x[0] < y[0] ? -1 : 1)
//# JSON
[JSON.stringify({ a: [1, null, undefined, () => 1, NaN], b: undefined, c: "å\n\"\u0001", d: new Date(0), e: /x/, f: new Map([[1, 2]]), g: Infinity }), JSON.stringify("a"), JSON.stringify(null), JSON.stringify(undefined), JSON.stringify([undefined]), JSON.stringify(1e21), JSON.stringify(-0)]
[JSON.stringify({ a: 1, b: [1, { c: 2 }], d: [], e: {} }, null, 2), JSON.stringify([1, 2], null, "--"), JSON.stringify({ a: 1 }, null, 20), JSON.stringify([], null, 2), JSON.stringify({ a: { b: 1 } }, null, "\t")]
[JSON.stringify({ a: 1, b: 2, c: { a: 3 } }, ["c", "a"]), JSON.stringify({ a: 1, b: "x" }, (k, v) => typeof v === "number" ? v * 2 : v), JSON.stringify({ a: 1, b: 2 }, (k, v) => k === "a" ? undefined : v), JSON.stringify([new Date(0)], (k, v) => typeof v)]
[JSON.parse('{"a":[1,{"b":null}],"c":"\\u00e5\\n"}'), JSON.parse("5"), JSON.parse(' "x" '), JSON.parse("[1e3,-0.5]"), JSON.parse('{"a":1,"a":2}'), JSON.parse("true"), JSON.parse('{"b":1,"2":0,"1":0}')]
[JSON.parse('{"a":1,"b":[2,3]}', (k, v) => typeof v === "number" ? v + 1 : v), JSON.parse('{"a":1,"b":2}', (k, v) => k === "a" ? undefined : v), JSON.parse('[1,2]', function (k, v) { return Array.isArray(v) ? v.length : v })]
[JSON.stringify("\u2028\ud83d\ude00/"), JSON.stringify({ "a\"b": 1 }), JSON.stringify([[]]), JSON.stringify(true), JSON.stringify(new Error("x")), JSON.stringify({ toJSON: 1 }), JSON.stringify([1, [2, [3]]])]
//# dates
[new Date(0).toISOString(), new Date("2026-12-30").getTime(), new Date("2026-12-30T10:15:00Z").getTime(), new Date("2026-12-30T10:15:00+02:00").toISOString(), new Date(2026, 0, 31, 12).getMonth(), new Date(NaN).getTime(), new Date("nonsense").getTime(), new Date(2026, 12, 1).getFullYear()]
[new Date(2026, 11, 30, 9, 5, 7, 8).getTime(), new Date(2026, 5).getDate(), new Date(99, 0).getFullYear(), new Date(2024, 1, 30).getDate(), new Date(2026, 0, 0).getDate(), new Date(2026, 0, 1, -1).getHours(), Date.UTC(2026, 0, 1), Date.UTC(2026), new Date("2026-06-15T12:00").getHours(), new Date("2026-06-15 12:30").getMinutes()]
[new Date(2026, 11, 30).toDateString(), new Date(2026, 5, 1, 13, 5).toString().slice(0, 33), new Date(2026, 5, 1, 13, 5).toTimeString().slice(0, 17), new Date(Date.UTC(2026, 11, 30, 9)).toUTCString(), new Date(NaN).toString(), String(new Date(NaN)), new Date(NaN).toJSON(), JSON.stringify({ d: new Date(1e12) })]
[(d => (d.setDate(d.getDate() + 5), d.getMonth()))(new Date(2026, 0, 29)), (d => (d.setMonth(d.getMonth() + 1), d.getDate()))(new Date(2026, 0, 31)), (d => (d.setHours(25), d.getDate()))(new Date(2026, 0, 1)), (d => d.setFullYear(2027))(new Date(2026, 0, 1)), (d => (d.setHours(0, 0, 0, 0), d.getTime()))(new Date(2026, 5, 1, 13, 5)), (d => (d.setTime(5), +d))(new Date())]
[new Date(2026, 2, 29, 1, 30).getTime(), new Date(2026, 2, 29, 2, 30).getTime(), new Date(2026, 9, 25, 2, 30).getTime(), (new Date(2026, 2, 30) - new Date(2026, 2, 29)) / 36e5, new Date(2026, 6, 1).getTimezoneOffset(), new Date(2026, 0, 1).getTimezoneOffset(), new Date(1970, 0, 1).getTime(), new Date(1985, 6, 1).getTimezoneOffset()]
[new Date("12/30/2026").getTime(), new Date("Dec 30, 2026").getTime(), new Date("30 December 2026 14:00").getTime(), new Date("2026/12/30").getTime(), new Date("2026-1-5").getTime(), new Date("Wed Dec 30 2026 10:15:00 GMT+0100").getTime(), new Date("2026").getTime(), new Date("2026-12").getTime(), new Date("12/30/2026, 2:05:09 PM").getTime(), new Date("30/12/2026").getTime()]
[new Date("2026-02-30").getTime(), new Date("2026-02-30T00:00").getTime(), new Date("Feb 30, 2026").getTime(), new Date("2026-13-01").getTime(), new Date("").getTime(), new Date("2026-12-30T10:15:00.123456Z").getTime(), new Date("20261230").getTime(), new Date("2026-12-30T24:00:00Z").getTime(), new Date("Jan 1 2026 12:00 AM").getHours()]
[new Date(2026, 11, 30).getDay(), new Date("2026-12-30T23:30:00Z").getUTCDate(), new Date(1e12).getUTCHours(), new Date(5).getMilliseconds(), new Date(8.64e15).getTime(), new Date(8.64e15 + 1).getTime(), new Date(1.9).getTime(), new Date(null).getTime(), new Date(undefined).getTime(), new Date(true).getTime()]
[new Date(2026, 11, 30, 9, 5).toLocaleDateString("sv-SE"), new Date(2026, 11, 30, 9, 5).toLocaleTimeString("sv-SE"), new Date(2026, 11, 30, 9, 5).toLocaleString("sv-SE"), new Date(2026, 11, 30, 9, 5).toLocaleTimeString("sv-SE", { hour: "2-digit", minute: "2-digit" })]
[new Date(2026, 11, 30, 9, 5).toLocaleDateString("en-US"), new Date(2026, 11, 30, 9, 5).toLocaleTimeString("en-US"), new Date(2026, 11, 30, 9, 5).toLocaleString("en-US"), new Date(2026, 11, 30, 14, 5).toLocaleTimeString("en-US", { hour: "2-digit", minute: "2-digit" }), new Date(2026, 11, 30, 14, 5).toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit", hour12: false })]
[new Date(2026, 0, 5).toLocaleDateString("en-US", { month: "long", day: "numeric", year: "numeric" }), new Date(2026, 0, 5).toLocaleDateString("en-US", { weekday: "long" }), new Date(2026, 0, 5).toLocaleDateString("en-US", { month: "short", day: "numeric" }), new Date(2026, 0, 5).toLocaleDateString("en-US", { month: "2-digit", day: "2-digit", year: "numeric" }), new Date(2026, 0, 5).toLocaleDateString("en-US", { month: "short" })]
[new Date(2026, 0, 5).toLocaleDateString("en-US", { year: "numeric", month: "long" }), new Date(2026, 0, 5).toLocaleDateString("en-US", { weekday: "short", month: "short", day: "numeric" })]
[new Date(2026, 0, 5).toLocaleDateString("sv-SE", { weekday: "long", day: "numeric", month: "long" }), new Date(2026, 0, 5).toLocaleDateString("sv-SE", { month: "long" }), new Date(2026, 0, 5).toLocaleDateString("sv-SE", { day: "numeric", month: "short", year: "numeric" }), new Date(2026, 0, 5).toLocaleDateString("sv-SE", { weekday: "short" }), new Date(2026, 0, 5).toLocaleDateString("sv-SE", { year: "numeric", month: "2-digit", day: "2-digit" })]
[new Date(2026, 0, 5).toLocaleDateString("sv-SE", { dateStyle: "full" }), new Date(2026, 0, 5).toLocaleDateString("sv-SE", { dateStyle: "medium" })]
[new Date(2026, 0, 5).toLocaleDateString("en-GB"), new Date(2026, 0, 5).toLocaleDateString("de-DE"), new Date(2026, 0, 5).toLocaleDateString("fr-FR"), new Date(2026, 0, 5).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" })]
[new Date(2026, 0, 5).toLocaleDateString("de-DE", { day: "2-digit", month: "long", year: "numeric" }), new Date(2026, 0, 5).toLocaleDateString("en-US", { dateStyle: "medium" }), new Date(2026, 0, 5).toLocaleDateString("en-US", { dateStyle: "short" }), new Date(2026, 0, 5).toLocaleDateString("en-US", { dateStyle: "full" })]
[new Date(Date.UTC(2026, 5, 1, 12)).toLocaleString("sv-SE", { timeZone: "UTC" }), new Date(Date.UTC(2026, 5, 1, 12)).toLocaleString("sv-SE", { timeZone: "America/New_York" }), new Date(Date.UTC(2026, 5, 1, 12)).toLocaleTimeString("en-US", { timeZone: "Asia/Tokyo" }), new Date(Date.UTC(2026, 11, 1, 12)).toLocaleString("sv-SE", { timeZone: "Europe/Stockholm" })]
//# numbers as a country writes them
[(1234567.891).toLocaleString("en-US"), (1234567.891).toLocaleString("sv-SE"), (1234567.891).toLocaleString("de-DE"), (0.5).toLocaleString("en-US"), (-1234.5).toLocaleString("en-US"), (NaN).toLocaleString("en-US"), (1234).toLocaleString("fr-FR"), (-5).toLocaleString("sv-SE")]
[(1234.5).toLocaleString("en-US", { minimumFractionDigits: 2 }), (1234.5678).toLocaleString("en-US", { maximumFractionDigits: 2 }), (1234.5678).toLocaleString("sv-SE", { maximumFractionDigits: 0 }), (5).toLocaleString("en-US", { minimumIntegerDigits: 2 }), (1234.5).toLocaleString("en-US", { useGrouping: false }), (2.345).toLocaleString("en-US", { maximumFractionDigits: 2 }), (2.5).toLocaleString("en-US", { maximumFractionDigits: 0 })]
[(1234.5).toLocaleString("en-US", { style: "currency", currency: "USD" }), (-1234.5).toLocaleString("en-US", { style: "currency", currency: "USD" }), (1234.5).toLocaleString("sv-SE", { style: "currency", currency: "SEK" }), (1234.5).toLocaleString("de-DE", { style: "currency", currency: "EUR" }), (1234.5).toLocaleString("en-US", { style: "currency", currency: "EUR" })]
[(1234.5).toLocaleString("en-US", { style: "currency", currency: "SEK" }), (1234.5).toLocaleString("en-GB", { style: "currency", currency: "GBP" }), (1234).toLocaleString("en-US", { style: "currency", currency: "USD", maximumFractionDigits: 0 }), (1234.5).toLocaleString("ja-JP", { style: "currency", currency: "JPY" })]
[(0.256).toLocaleString("en-US", { style: "percent" }), (0.256).toLocaleString("sv-SE", { style: "percent", minimumFractionDigits: 1 }), new Intl.NumberFormat("en-US").format(1234.5), new Intl.NumberFormat("sv-SE", { style: "currency", currency: "SEK", minimumFractionDigits: 0 }).format(99), [1, 2.5].map(new Intl.NumberFormat("en-US", { minimumFractionDigits: 1 }).format)]
//# the rest of the language
[(x => x * 2)(4), (function () { return arguments.length })(1, 2), (() => { })(), (function f(n) { return n ? n * f(n - 1) : 1 })(5), (a => b => a + b)(1)(2), ((a, b = a) => [a, b])(1), (() => ({}))(), ((a, b) => a + b).length, (function named() { }).name]
[1, 2, 3].map(x => { if (x == 2) return "two"; return x })
[void 0, (1, 2), !0, typeof typeof 1, -(-1), +-+1, 5 - -5, 1 ? 2 : 3 ? 4 : 5, 0 ? 1 : 0 ? 2 : 3]
[String(null), String(undefined), String([1, 2]), String({}), String(true), String(() => 1), Boolean("false"), Object("a") == "a", Number("0x"), Array.from("x").length]
[structuredClone({ a: [1, { b: 2 }] }), (o => { const c = structuredClone(o); c.a.push(1); return o })({ a: [] }), structuredClone(new Map([[1, { a: 1 }]])), structuredClone(new Set([1])), structuredClone(new Date(5))]
[await 5, await Promise.resolve(6), await Promise.all([1, Promise.resolve(2)]), await (async () => 7)(), await Promise.race([8, 9]), await new Promise(r => r(10)), await Promise.any([Promise.reject(1), 11])]
await Promise.allSettled([1, Promise.reject("no"), Promise.resolve(3)])
[await Promise.reject(new Error("x")).catch(e => e.message), await Promise.resolve(1).then(x => x + 1).then(x => x * 2), await Promise.resolve(1).finally(() => 5), await Promise.reject(1).then(() => 2, e => e + 10), await Promise.reject("a").catch(() => "b").then(x => x + "c")]
[Math.max.apply(null, [1, 5, 2]), Math.max.call(null, 1, 2), ((a, b) => a + b).apply(null, [1, 2]), (function () { return this.x }).call({ x: 5 }), (function (a) { return this.x + a }).bind({ x: 5 })(1), ["1", "2"].map(Number).reduce((a, b) => a + b)]
[[1, 2, 3].keys().next().value, new Map([["a", 1]]).entries().next().value, new Set([5]).values().next().value, "a1".matchAll(/\d/g).next().value[0], [].values().next().done]
["Dec 30, 2026", "30 Dec 2026", "2026/12/30", "12/30/2026", "December 30, 2026 10:15", "2026-12-30 10:15", "2026-12-30T10:15", "Wed Dec 30 2026", "Wed, 30 Dec 2026 10:15:00 GMT", "2026-12-30T10:15:00+02:00", "30/12/2026", "2026-13-01", "20261230", "10:15"].map(s => new Date(s).getTime())
["(a) => a", "x"].map(s => s.replace(/[()]/g, "\\$&"))
Object.prototype.hasOwnProperty.call({ a: 1 }, "a")
({ a: 1 }).hasOwnProperty("a")
[Array.isArray([]), Array.isArray({}), Array.from({ length: 3 }, (_, i) => i * 2), Array(3).fill(0), new Array(4).join("-"), [...Array(3).keys()]]
Object.entries({ b: 2, a: 5, c: 3 }).sort(([, a], [, b]) => b - a).map(([k, v]) => `${k}=${v}`).join("&")
["Åsa", "anna", "Örjan", "Bo", "ärlig", "ola"].sort((a, b) => a.localeCompare(b, "sv"))
["a10", "a9", "a1"].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }))
["b", "A", "a", "B"].sort((a, b) => a.localeCompare(b, "en", { sensitivity: "base" }))
"Crème Brûlée".normalize("NFD").replace(/[\u0300-\u036f]/g, "")
[1234567.891, 0, -5.5, 1e9].map(n => n.toLocaleString("sv-SE"))
[1234.5, -99.999, 0].map(n => n.toLocaleString("sv-SE", { style: "currency", currency: "SEK" }))
[1234.5, 0.256].map(n => n.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 }))
[0.256, 1.5].map(n => n.toLocaleString("en-US", { style: "percent", maximumFractionDigits: 1 }))
new Date(2026, 11, 30, 14, 5, 9).toLocaleDateString("sv-SE", { weekday: "long", year: "numeric", month: "long", day: "numeric" })
new Date(2026, 11, 30, 14, 5, 9).toLocaleDateString("en-GB", { day: "2-digit", month: "short", year: "numeric" })
new Date(2026, 11, 30, 14, 5, 9).toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit", hour12: true })
new Date(2026, 11, 30, 14, 5, 9).toLocaleString("en-US")
new Date(2026, 11, 30, 14, 5, 9).toLocaleString("sv-SE")
new Date(2026, 11, 30, 14, 5, 9).toString().slice(0, 24)
[new Date(2026, 1, 29), new Date(2024, 1, 29), new Date(2026, 12, 1), new Date(2026, 0, 0), new Date(2026, 5, 15, 25, 61)].map(d => [d.getFullYear(), d.getMonth(), d.getDate(), d.getHours(), d.getMinutes()])
(d => { d.setDate(d.getDate() + 45); return [d.getMonth(), d.getDate()] })(new Date(2026, 10, 20))
(() => { const a = new Date(2026, 0, 1), b = new Date(2026, 11, 31); return Math.round((b - a) / 86400000) })()
(d => { const t = new Date(d); t.setDate(t.getDate() + 4 - (t.getDay() || 7)); return Math.ceil(((t - new Date(t.getFullYear(), 0, 1)) / 86400000 + 1) / 7) })(new Date(2026, 11, 30))
JSON.stringify({ d: new Date(0), n: null, u: undefined, f: () => 1, nan: NaN, a: [undefined, () => 1], o: { toJSON() { return "x" } } })
JSON.stringify({ a: [1, { b: [] }], c: {} }, null, "\t")
JSON.stringify({ a: 1, b: { a: 2, c: 3 } }, ["a", "b"])
JSON.stringify({ a: 1, b: "x" }, (k, v) => typeof v === "number" ? v + 1 : v)
JSON.stringify("\u2028\u0007é\"\\/")
JSON.parse('{"a":1,"b":[1,2,{"c":null}]}', (k, v) => Array.isArray(v) ? v.length : v)
[JSON.stringify(undefined), JSON.stringify(null), JSON.stringify([NaN, Infinity]), JSON.stringify(new Map([[1, 2]])), JSON.stringify(Object.create(null))]
"a,b;c d".split(/[,; ]/)
"2026-12-30".split("-").map(Number)
"one  two".split(" ")
"abc".split("", 2)
"line1\r\nline2\nline3".split(/\r?\n/)
"key=value=more".split("=", 2)
"  a  b ".split(/\s+/)
"aXbXc".split("X").reverse().join("X")
(s => { const [h, ...t] = s.split(" "); return [h, t.length] })("a b c")
"a-b_c d".replace(/[-_ ](.)/g, (_, c) => c.toUpperCase())
"helloWorldFooBar".replace(/([A-Z])/g, " $1").toLowerCase()
"hello world".replace(/\b\w/g, c => c.toUpperCase())
"1234567".replace(/\B(?=(\d{3})+(?!\d))/g, " ")
"aaa".replace("a", "$$"), "aaa".replaceAll("a", "$&$&")
"x1y22".replace(/(?<l>[a-z])(?<n>\d+)/g, (...a) => { const g = a.at(-1); return g.n + g.l })
"price: $5.00, $10".match(/\$\d+(\.\d+)?/g)
"a1b2".match(/(\w)(\d)/)
[..."a=1&b=2".matchAll(/(\w)=(\d)/g)].map(m => [m[1], m[2], m.index])
/(?<=\$)\d+/.exec("cost $42")[0]
/^(?:\+46|0)7\d{8}$/.test("0701234567")
/^[\w.+-]+@[\w-]+\.[\w.]+$/.test("a.b+c@example.org")
(r => [r.test("aa"), r.lastIndex, r.test("aa"), r.lastIndex, r.test("aa"), r.lastIndex])(/a/g)
(r => [r.exec("xaxa").index, r.exec("xaxa").index, r.exec("xaxa")])(/a/g)
(r => { r.lastIndex = 1; return [r.test("ba"), r.lastIndex, r.test("ba")] })(/a/y)
[parseInt("08"), parseInt("0x1F"), parseInt("12abc"), parseInt(""), parseInt("  7 "), parseInt("-0"), parseInt("1e3"), parseFloat("1.5.2"), parseFloat(".5"), parseFloat("-.5e2x")]
[Number(""), Number(" 12 "), Number("12px"), Number("1,5"), Number(null), Number(undefined), Number(true), Number([]), Number([5]), Number("0b101"), Number("-0x10"), Number("1e-7")]
[0.1 * 3, 1 / 3, 100 / 3, 1e21 + 1, 123456789012345680000, 5e-324, 1.7976931348623157e308, -0, 0.000001, 1e-7]
[(25).toString(36), (0.5).toString(2), (-255).toString(16), (3.14159).toFixed(3), (1e21).toFixed(2), (0.000001234).toExponential(2), (1234.5678).toPrecision(2), (0).toPrecision(3)]
[1.005 * 100, Math.round(1.005 * 100) / 100, Math.round(-0.5), Math.round(2.5), Math.round(-2.5), Math.sign(-3), Math.hypot(3, 4), Math.cbrt(27), Math.log10(1000), Math.log2(8)]
[Math.max(), Math.min(), Math.max(1, "3", 2), Math.max(1, NaN), Math.max(...[]), Math.trunc(-4.7), Math.fround(5.5), Math.clz32(1)]
[5 & 3, 5 | 3, 5 ^ 3, ~5, 5 << 2, -5 >> 1, -5 >>> 28, 2 ** 3 ** 2, (-2) ** 2, 7 % -3, -7 % 3, 5.5 % 2]
[1 < 2 < 3, 3 > 2 > 1, "b" > "a", "B" > "a", "10" < "9", 10 < "9", null >= 0, undefined == 0, null == 0, "" == 0, "0" == false, [] == false, [1] == 1, NaN != NaN]
["5" + 3, "5" - 3, 5 + +"3", "5" * "2", true + 1, [] + [], [] + {}, null + 1, undefined + 1, "a" + null, 1 + [2], 1 + { a: 1 }]
[typeof null, typeof undefined, typeof [], typeof (() => 1), typeof 1, typeof "s", typeof NaN, typeof new Date(), typeof /a/]
[1, 2, 3, 4, 5].slice(-3, -1).concat([9], 8, [[7]])
(a => { a.length = 2; a[4] = 5; return [a.length, a.indexOf(5)] })([1, 2, 3])
(a => { const r = a.splice(-2, 1, "x", "y"); return [a, r] })([1, 2, 3, 4])
[3, 1, 2].toSorted().with(0, 9).toSpliced(1, 1)
[[1, [2, [3, [4]]]].flat(), [1, [2, [3, [4]]]].flat(2), [1, 2].flatMap(x => [x, [x * 2]])]
[[1, 2, 3].includes(NaN), [NaN].includes(NaN), [NaN].indexOf(NaN), [1, 2, 1].lastIndexOf(1), [1, 2, 3].findLastIndex(x => x < 3)]
[1, 2, 3, 4].reduceRight((a, b) => a + "-" + b)
["a", "b"].entries().toArray()
Object.groupBy([1, 2, 3, 4], x => x % 2 ? "odd" : "even")
[...Map.groupBy([1, 2, 3], x => x > 1).entries()]
(m => { m.set(NaN, 1).set("1", 2).set(1, 3); m.delete("1"); return [m.size, m.get(NaN), [...m], m.has("1")] })(new Map())
(s => [s.size, s.has(2), [...s].join(), s.add(9).size, s.delete(1), [...s.union(new Set([5]))]])(new Set([1, 2, 2, 3]))
(o => { const { a, ...rest } = o; const { b: { c = 5, d } = {}, e = 6 } = rest; return [a, c, d, e, rest] })({ a: 1, b: { d: 4 } })
(([a, , b = 3, ...c]) => [a, b, c])([1, 2, undefined, 4, 5])
((a, { b = 2, c } = {}, ...d) => [a, b, c, d])(1, undefined, 3, 4)
(() => { let a = 1, b = 2; [a, b] = [b, a]; return [a, b] })()
(() => { let i = 0; const o = { [`k${i++}`]: i, [`k${i++}`]: i }; return o })()
(o => [o?.a?.b, o?.x?.y.z, o.f?.(), o.a?.["b"], o?.["a"].b, delete o?.a, o])({ a: { b: 1 } })
[null ?? "d", 0 ?? "d", "" || "d", 0 || null, 1 && 2, null?.x, (void 0)?.[1]]
(() => { const f = []; for (let i = 0; i < 3; i++) f.push(() => i); for (var j = 0; j < 3; j++) f.push(() => j); return f.map(x => x()) })()
(() => { const r = []; outer: for (const a of [1, 2, 3]) { for (const b of [1, 2, 3]) { if (b === a) continue outer; if (a === 3) break outer; r.push([a, b]) } } return r })()
(x => { switch (true) { case x < 5: return "small"; case x < 10: return "mid"; default: return "big" } })(7)
(() => { let s = ""; for (const k in { b: 1, a: 2, 1: 3, 0: 4 }) s += k; for (const i in ["x", "y"]) s += i; return s })()
(() => { try { return "try" } finally { } })()
(() => { const l = []; try { try { throw new Error("a") } finally { l.push("f") } } catch (e) { l.push(e.message) } return l })()
(() => { try { null.f() } catch (e) { return [e.name, e instanceof TypeError, e.constructor === TypeError, String(e).slice(0, 10)] } })()
(() => { class_ = 5; return class_ })()
(function () { return [arguments.length, [...arguments].join(), Array.prototype.slice.call(arguments, 1)] })(1, 2, 3)
(() => { const add = a => b => c => a + b + c; return add(1)(2)(3) })()
(() => { const memo = {}; const fib = n => n in memo ? memo[n] : memo[n] = n < 2 ? n : fib(n - 1) + fib(n - 2); return fib(50) })()
(() => { const o = { n: 1, inc() { this.n++; return this }, get: function () { return this.n } }; return o.inc().inc().get() })()
(o => { for (const [k, v] of Object.entries(o)) if (v === null) delete o[k]; return Object.keys(o) })({ a: 1, b: null, c: 2 })
[Object.freeze([1]).length, Object.isFrozen(Object.freeze({})), Object.is(-0, 0), Object.is(NaN, NaN), Object.fromEntries(new Map([["a", 1]]))]
["abc".at(-1), "abc".charAt(5), "abc"[5], "abc".charCodeAt(1), "abc".codePointAt(0), "abc".substring(2, 0), "abc".substr(-2, 1), "abc".slice(2, 1), "abc".indexOf(""), "abc".lastIndexOf("c", -5)]
["abc".padStart(6, "12"), "abc".padEnd(2), "5".padStart(3, 0), "ab".repeat(0), " \t\nx\u00a0 ".trim(), "abc".startsWith("b", 1), "abc".endsWith("b", 2), "a\tb".length]
["ß".toUpperCase(), "İ".toLowerCase().length, "ÅÄÖ".toLowerCase(), "ΑΣ".toLowerCase()]
[encodeURIComponent("a b&c=å/é?"), encodeURI("http://x.se/a b?c=å#d"), decodeURIComponent("%C3%A5%20"), escape("å b→/?"), unescape("%E5%20b%u2192%zz"), unescape(escape("😀a+")), decodeURIComponent(escape(atob(btoa(unescape(encodeURIComponent("åäö→")))))), btoa("abc"), atob("YWJj")]
[isNaN("abc"), isNaN(""), Number.isNaN("abc"), isFinite("5"), Number.isInteger(5.0), Number.isSafeInteger(2 ** 53), Number.MAX_SAFE_INTEGER, Number.EPSILON > 0, Number.MIN_VALUE]
[..."banana"].reduce((m, c) => ({ ...m, [c]: (m[c] ?? 0) + 1 }), {})
Array.from(new Map([["x", 1], ["y", 2]]), ([k, v]) => k + v)
[["b", 2], ["a", 1]].sort().flat()
[10, 9, 1, undefined, null, "z", 5].sort()
[true, false, true].sort().concat([[]].length)
[{ n: "b", v: 1 }, { n: "a", v: 1 }, { n: "c", v: 0 }].sort((a, b) => a.v - b.v || a.n.localeCompare(b.n)).map(x => x.n).join("")
"The quick brown fox".split(" ").map(w => w.length).reduce((a, b) => Math.max(a, b))
(s => s.split("\n").slice(1).map(l => l.split(";")).filter(c => c.length > 1).map(([n, v]) => ({ n, v: parseFloat(v.replace(",", ".")) })))("name;value\na;1,5\nb;2\n")
(t => t.trim().split(/\n/).map(r => r.split("|").map(c => c.trim())).map(([a, b]) => `${a}:${b}`).join())(" x | 1 \n y | 2 ")
`${[1, 2]}${{}}${null}${undefined}${() => 1}${/a/g}${true}${-0}`
[0, 1, 2].map(String).map(parseInt)
["1", "2", "3"].map(parseInt)
[1, 2, 3].map((x, i, a) => a.length * x + i)
[[0, -1, 5].some(Boolean), [0, null, ""].every(x => !x), [].every(x => false), [].some(x => true)]
[new Date(NaN).getTime(), new Date(2026, 0).getMonth(), new Date("2026-01-01").toISOString(), Date.UTC(2026, 0, 1), new Date(0).toJSON(), isNaN(new Date("x")), typeof Date.now()]
[new Error("a").message, new Error("a", { cause: 5 }).cause, `${new RangeError("b")}`, new Error("c") + "", Object.keys(new Error("d")), JSON.stringify(new Error("e"))]
[structuredClone([1, { a: new Date(0) }])[1].a.getTime(), [1, 2, 3].at(-4), [..."ab"].entries().next(), new Set("hello").size]
await (async () => { const r = []; for await (const x of [Promise.resolve(1), 2]) r.push(x); return r })()
await Promise.all([1, 2, 3].map(async x => { await null; return x * 2 }))
await (async () => { try { await Promise.reject(new Error("no")) } catch (e) { return "caught " + e.message } })()
await new Promise((ok, no) => setTimeout(() => ok("late"), 1))
[Object.prototype.toString.call([]), Object.prototype.toString.call(null), Object.prototype.toString.call(new Date()), Object.prototype.toString.call({}), Object.prototype.toString.call("x"), Object.prototype.toString.call(new Error("x"))]
[Array.prototype.map.call("abc", c => c + c), Array.prototype.concat.apply([], [[1], [2, 3]]), String.prototype.trim.call(" a ")]
[[].constructor === Array, "".constructor === String, (5).constructor.name, new Map().constructor === Map, new TypeError("x").constructor.name, new Date().constructor === Date, (() => 1).constructor.name]
(o => { o.a = 2; o.b = 3; delete o.a; return [o, Object.isFrozen(o), Object.isFrozen({}), Object.isFrozen(5)] })(Object.freeze({ a: 1 }))
(l => { const said = []; for (const f of [() => l.push(1), () => l.sort(), () => l.pop()]) try { f() } catch (e) { said.push(e.name) } l[0] = 9; return [l, said, l.slice().reverse(), [...l, 4]] })(Object.freeze([3, 2]))
JSON.stringify({ a: { v: 1, toJSON() { return { got: this.v } } }, b: [{ toJSON: k => k + "!" }], c: { toJSON() { return undefined } } })
(a => { a.push({ toJSON() { a.push(1); return a.length } }, 2); return [JSON.stringify(a), JSON.stringify(a, null, 1), JSON.stringify(a, (k, v) => typeof v == "number" ? v * 2 : v)] })([])
(s => { const d = new Date(0), f = () => 1; s.add(d).add(f).add(d).add(f).add(new Date(0)).add(s); return [s.size, s.has(d), s.has(f), s.has(s), s.has(new Date(0))] })(new Set())
(3e18).toString(36)
(14500835900000000000).toString(16)
(({ a, ...rest }) => rest)("abc")
new Date("  2026-12-30").getTime()
Object.assign("b")
({ get value() { return 1; } }).value
(a => { a.push(a, 3); return [String(a), a.join("-"), a.toLocaleString(), a + "", a.flat().length] })([1, 2])
(a => { const b = [a]; a.push(b, b); return [String(a), String(b), a.join(";")] })([1])
(() => { let a = [1]; for (let i = 0; i < 100; i++) a = [a]; return [String(a), a.flat(Infinity), JSON.stringify(a).length] })()
(o => { o.list = [1, o]; const said = []; for (const f of [() => JSON.stringify(o), () => JSON.stringify(o.list), () => JSON.stringify([o.list, 1])]) try { f() } catch (e) { said.push(e.name) } return said })({})
(o => JSON.stringify([o, o, { o }]))({ a: 1 })
//# what a value can do, looked at without calling it
[typeof "a".trim, typeof [].map, typeof (5).toFixed, typeof new Date(0).getTime, typeof new Map().get, typeof new Set().has, typeof /a/.test, typeof (() => 1).call, typeof "a".nope, typeof [].nope, typeof /a/.nope]
[!![].push, "a".matchAll ? 1 : 0, [].forEach && 2, "a".split !== undefined, "push" in [], "length" in [], "nope" in [], typeof [].concat.bind]
[[1, 2], "ab", 5, {}, null].map(x => x && typeof x.map === "function" ? "list" : x && typeof x.trim === "function" ? "text" : "other")
[[1, 2, 3].join``, "a-b".split`-`, String.raw`a\n${1}`, ((s, ...v) => s.join("?") + v)`x${1}y${2}`]
