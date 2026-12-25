// Checks a value against one of the schemas of core/schemas/, with the JSON Schema words those
// schemas use and no others: a word this file does not know is an error, so a schema can never ask
// for something the tests skip. No package is needed for so little.

/** Words that ask for nothing. */
const NOTES = new Set(['$schema', '$id', 'title', 'description', '$defs']);

const typeOf = (/** @type {unknown} */ v) => (v === null ? 'null' : Array.isArray(v) ? 'array' : typeof v);

/** @type {Record<string, (want: any, value: any, ctx: Ctx, schema: any) => string[]>} */
const WORDS = {
  type(want, value, { at }) {
    const types = [want].flat();
    const ok = types.some((t) => (t === 'integer' ? Number.isInteger(value) : t === typeOf(value)));
    return ok ? [] : [`${at}: ${typeOf(value)} is not ${types.join(' or ')}`];
  },
  const: (want, value, { at }) => (value === want ? [] : [`${at}: ${JSON.stringify(value)} is not ${JSON.stringify(want)}`]),
  enum: (want, value, { at }) => (want.includes(value) ? [] : [`${at}: ${JSON.stringify(value)} is not one of ${want.join(', ')}`]),
  minimum: (want, value, { at }) => (typeof value !== 'number' || value >= want ? [] : [`${at}: ${value} is below ${want}`]),
  maximum: (want, value, { at }) => (typeof value !== 'number' || value <= want ? [] : [`${at}: ${value} is above ${want}`]),
  required: (want, value, { at }) =>
    typeOf(value) === 'object' ? want.filter((k) => !Object.hasOwn(value, k)).map((k) => `${at}.${k}: missing`) : [],
  properties: (want, value, ctx) =>
    typeOf(value) === 'object'
      ? Object.keys(want)
          .filter((k) => Object.hasOwn(value, k))
          .flatMap((k) => check(want[k], value[k], { ...ctx, at: `${ctx.at}.${k}` }))
      : [],
  additionalProperties(want, value, ctx, schema) {
    if (typeOf(value) !== 'object') return [];
    const others = Object.keys(value).filter((k) => !Object.hasOwn(schema.properties ?? {}, k));
    if (want === false) return others.map((k) => `${ctx.at}.${k}: not a known name`);
    return others.flatMap((k) => check(want, value[k], { ...ctx, at: `${ctx.at}.${k}` }));
  },
  items: (want, value, ctx) => (Array.isArray(value) ? value.flatMap((v, i) => check(want, v, { ...ctx, at: `${ctx.at}[${i}]` })) : []),
  $ref(want, value, ctx) {
    const name = /^#\/\$defs\/([\w-]+)$/.exec(want)?.[1];
    if (!name || !ctx.root.$defs?.[name]) throw new Error(`${ctx.at}: "$ref": "${want}" names nothing in $defs`);
    return check(ctx.root.$defs[name], value, ctx);
  },
};

/** @typedef {{ root: any, at: string }} Ctx */

/** @returns {string[]} */
function check(/** @type {any} */ schema, /** @type {any} */ value, /** @type {Ctx} */ ctx) {
  return Object.keys(schema).flatMap((word) => {
    if (NOTES.has(word)) return [];
    if (!Object.hasOwn(WORDS, word)) throw new Error(`${ctx.at}: tests/support/json-schema.mjs does not know "${word}"`);
    return WORDS[word](schema[word], value, ctx, schema);
  });
}

/** What is wrong with `value`, one line each (`$.phase: "x" is not one of ...`); empty when it fits. */
export function schemaProblems(/** @type {any} */ schema, /** @type {any} */ value) {
  return check(schema, value, { root: schema, at: '$' });
}
