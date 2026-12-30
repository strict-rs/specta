import {
  ADJACENT_SCHEMA,
  CLOSED_DETAILS_SCHEMA,
  CLOSED_RECORD_SCHEMA,
  CONTACT_DESERIALIZE_SCHEMA,
  CONTACT_SERIALIZE_SCHEMA,
  EVENT_DESERIALIZE_SCHEMA,
  EVENT_SERIALIZE_SCHEMA,
  EXTERNAL_SCHEMA,
  OPEN_RECORD_SCHEMA,
  RECURSIVE_SCHEMA,
  UNTAGGED_SCHEMA,
  genericSchema,
  FORWARD_SCHEMA as inferredForward,
  INTEGER_DOMAINS_SCHEMA as inferredIntegers,
  TEXT_DOMAINS_SCHEMA as inferredText,
} from './generated/records';
import {
  CHECKED_ROOT_DESERIALIZE_SCHEMA,
  CHECKED_ROOT_SERIALIZE_SCHEMA,
  DOMAINS_SCHEMA,
  GENERIC_MAP_HOLDER_DESERIALIZE_SCHEMA,
  GENERIC_MAP_HOLDER_SERIALIZE_SCHEMA,
  alternatingSchema,
  branchSchema,
  genericMapSchema as checkedMap,
  genericSchema as checkedPair,
  dependentSchema,
  keyedDefaultSchema,
  mixedSchema,
  overlapSchema,
  replySchema,
} from './generated/checked';
import {
  ContextualExternalWrapperSchema,
  ExternalEnumSchema,
  GenericMapHolderSchema,
  MapOnlyExternalWrapperSchema,
  OptionalFlattenSchema,
  OptionalProtoSchema,
  ProtoFieldSchema,
  RecursiveSchema,
  UntaggedMatchingFieldSchema,
  WireConstraintsSchema,
  WireTypesSchema,
  GenericSchema as defaultPair,
} from './generated/bindings';
import {
  alternatingKeys,
  contentField,
  contextualCases,
  emptyMaps,
  externalConflict,
  genericMaps,
  highSurrogate,
  invalidConstraints,
  invalidGenericMaps,
  keyFields,
  lowSurrogate,
  mapWrapperCases,
  maxU64,
  overflowI32,
  overflowU64,
  payloadField,
  populatedMaps,
  protoField,
  protoKey,
  selectedRows,
  sequence,
  supplementary,
  untaggedCases,
  variants,
  wireConstraints,
  wrongLevels,
  wrongRows,
} from '../wire-cases';
import { expect, expectTypeOf, it } from 'bun:test';
import {
  CONTACT_DESERIALIZE_SCHEMA as explicitContactInput,
  CONTACT_SERIALIZE_SCHEMA as explicitContactOutput,
  FORWARD_SCHEMA as explicitForward,
  INTEGER_DOMAINS_SCHEMA as explicitIntegers,
  TEXT_DOMAINS_SCHEMA as explicitText,
} from './generated/explicit';
import type { Contact_Deserialize as ContactInput } from './generated/records';
import type { Contact_Deserialize as ExplicitContact } from './generated/explicit';
import { OWNER_SCHEMA as ReceivedOwner } from './generated/received';
import { OWNER_SCHEMA as SentOwner } from './generated/sent';
import type { WireTypes } from './generated/bindings';
import { z } from 'zod';

function decoded<Output>(output: Output): z.ZodSafeParseSuccess<Output> {
  return { success: true, [contentField]: output };
}

const itemField = 'item';
const byteOverflow = 256;
const zeroCount = 0;

it('a literal selects the only branch that can decode the payload', () => {
  const transformedInputs: string[] = [];
  const textPayload = z.strictObject({ text: z.string() });
  const payload = textPayload.transform(({ text }: Readonly<z.output<typeof textPayload>>) => {
    transformedInputs.push(text);
    return text.length;
  });
  const problem = z.strictObject({ code: z.string(), cause: z.strictObject({ line: z.int() }) });
  const reply = replySchema(payload.optional(), problem);
  type Input = z.input<typeof reply>;
  type Output = z.output<typeof reply>;
  expectTypeOf<Extract<Input, { accepted: true }>['value']>().toEqualTypeOf<{ text: string }>();
  expectTypeOf<{ accepted: true; [payloadField]: undefined }>().not.toExtend<Input>();
  expectTypeOf<{ accepted: true }>().not.toExtend<Input>();
  expectTypeOf<Extract<Output, { accepted: true }>['value']>().toEqualTypeOf<number>();
  expectTypeOf<Extract<Output, { accepted: false }>['problem']>().toEqualTypeOf<z.output<typeof problem>>();
  expectTypeOf<{ accepted: true; [payloadField]: number; problem: z.output<typeof problem> }>().not.toExtend<Output>();
  expectTypeOf<{ accepted: false; [payloadField]: number; problem: z.output<typeof problem> }>().not.toExtend<Output>();
  expectTypeOf<{ accepted: true }>().not.toExtend<Output>();
  expect(reply.safeParse({ accepted: true, [payloadField]: { text: 'abc' } })).toEqual(
    decoded({ accepted: true, [payloadField]: 3 } as const),
  );
  const detail = { code: 'parse', cause: { line: 4 } };
  expect(reply.safeParse({ accepted: false, problem: detail })).toEqual(decoded({ accepted: false, problem: detail } as const));
  for (const invalid of [{ accepted: true }, { accepted: true, problem: detail }, { accepted: false, [payloadField]: 1 }]) {
    expect(reply.safeParse(invalid).success).toBe(false);
  }
  for (const [input, path, expected] of [
    [{ accepted: true, [payloadField]: { text: 4 } }, [payloadField, 'text'], 'string'],
    [{ accepted: false, problem: { code: 'parse', cause: 'lost' } }, ['problem', 'cause'], 'object'],
  ] as const) {
    const result = reply.safeParse(input);
    expect(result.success).toBe(false);
    if (!result.success) {
      expect(result.error.issues).toMatchObject([{ code: 'invalid_type', path: [...path], expected }]);
    }
  }
  const unknownTag = reply.safeParse({ accepted: 'yes', [payloadField]: { text: 'abc' } });
  expect(unknownTag.success).toBe(false);
  if (!unknownTag.success) {
    expect(unknownTag.error.issues).toMatchObject([
      { code: 'invalid_union', discriminator: 'accepted', options: [true, false], path: ['accepted'], errors: [] },
    ]);
  }
  expect(transformedInputs).toEqual(['abc']);
  // A structural bound applies to the error after validation. The wire input can have a different shape.
  const transformed = replySchema(
    payload,
    z.string().transform((code) => ({ code, cause: { line: code.length } })),
  );
  expectTypeOf<Extract<z.input<typeof transformed>, { accepted: false }>['problem']>().toEqualTypeOf<string>();
  expectTypeOf<z.output<typeof transformed>>().toEqualTypeOf<Output>();
  expect(transformed.safeParse({ accepted: false, problem: 'parse' })).toEqual(
    decoded({ accepted: false, problem: { code: 'parse', cause: { line: 5 } } } as const),
  );
  // @ts-expect-error The problem validator must return a record with a string code.
  replySchema(payload, z.strictObject({ code: z.number() }));
});

it('required and optional uses of the same validator keep separate presence rules', () => {
  const optional = z.string().optional();
  const mixed = mixedSchema(optional);
  type Output = z.output<typeof mixed>;
  expectTypeOf<Output['required']>().toEqualTypeOf<string>();
  expectTypeOf<Output['optional']>().toEqualTypeOf<string | undefined>();
  expectTypeOf<Output['siblings'][number]>().toEqualTypeOf<string | undefined>();
  const partial = { siblings: [], detail: { code: 'id', line: 1 } };
  for (const schema of [mixed, mixedSchema(z.string().default('missing'))]) {
    expect(schema.safeParse(partial).success).toBe(false);
    expect(schema.safeParse({ ...partial, required: undefined }).success).toBe(false);
    expect(schema.safeParse({ ...partial, required: 'ok' }).success).toBe(true);
  }
  const supplied = { ...partial, required: 'ok', optional: undefined, siblings: [undefined] };
  expect(mixed.safeParse(supplied)).toEqual(decoded(supplied));
});

it('recursive factories retain transformed outputs and defaults at every depth', () => {
  const length = z.string().transform((text) => text.length);
  const tree = branchSchema(length);
  expectTypeOf<z.input<typeof tree>['children'][number]['children'][number]['item']>().toEqualTypeOf<string>();
  type Descendant = z.output<typeof tree>['children'][number]['children'][number];
  expectTypeOf<Descendant['item']>().toEqualTypeOf<number>();
  expect(tree.safeParse({ [itemField]: 'x', children: [{ [itemField]: 'ab', children: [] }] })).toEqual(
    decoded({ [itemField]: 1, children: [{ [itemField]: 2, children: [] }] }),
  );
  const pair = checkedPair(length);
  expectTypeOf<z.input<typeof pair>>().toEqualTypeOf<{ first: string; second: string }>();
  expectTypeOf<z.output<typeof pair>>().toEqualTypeOf<{ first: number; second: number }>();
  expect(pair.safeParse({ first: 'a', second: 'bc' })).toEqual(decoded({ first: 1, second: 2 }));
  const original = { first: 'a', second: 'bc' };
  expect(checkedPair().safeParse(original)).toEqual(decoded(original));
});

it('applies map key validators in defaults and at alternating depths', () => {
  const rows = keyedDefaultSchema();
  expect(rows.safeParse(selectedRows)).toEqual(decoded(selectedRows));
  expect(rows.safeParse(wrongRows).success).toBe(false);
  const levels = alternatingSchema();
  type Root = z.output<typeof levels>;
  type Child = Root['children'][number];
  expectTypeOf<Root['next']>().toEqualTypeOf<number>();
  expectTypeOf<Child['next']>().toEqualTypeOf<boolean>();
  expectTypeOf<Child['children'][number]>().toEqualTypeOf<Root>();
  expect(levels.safeParse(alternatingKeys)).toEqual(decoded(alternatingKeys));
  for (const input of wrongLevels) {
    expect(levels.safeParse(input).success).toBe(false);
  }
});

it('checks the same Rust constraints on fields and record keys', () => {
  expect(WireConstraintsSchema.safeParse(wireConstraints)).toEqual(decoded(wireConstraints));
  type Output = z.output<typeof WireConstraintsSchema>;
  expectTypeOf<Output['active']>().toEqualTypeOf<true>();
  expectTypeOf<Output['ratio']>().toEqualTypeOf<number>();
  for (const input of invalidConstraints) {
    expect(WireConstraintsSchema.safeParse(input).success).toBe(false);
  }
});

it('uses the earlier output as the bound and default for the next validator', () => {
  const length = z.string().transform((text) => text.length);
  const pair = dependentSchema(length);
  expectTypeOf<z.input<typeof pair>>().toEqualTypeOf<{ original: string; replacement: string }>();
  expectTypeOf<z.output<typeof pair>>().toEqualTypeOf<{ original: number; replacement: number }>();
  expect(pair.safeParse({ original: 'ab', replacement: 'a' })).toEqual(decoded({ original: 2, replacement: 1 }));
  const narrow = dependentSchema(length, z.literal(sequence.first));
  expectTypeOf<z.output<typeof narrow>['replacement']>().toEqualTypeOf<typeof sequence.first>();
  expect(narrow.safeParse({ original: 'abc', replacement: 1 })).toEqual(decoded({ original: 3, replacement: 1 } as const));
  expect(narrow.safeParse({ original: 'abc', replacement: 2 }).success).toBe(false);
  // @ts-expect-error A string cannot replace a numeric output.
  dependentSchema(length, z.string());
});

it('selects the same wire direction for a bound, a default, and an explicit argument', () => {
  type Received = z.output<typeof ReceivedOwner>;
  type Sent = z.output<typeof SentOwner>;
  expectTypeOf<Received['item']['value']>().toEqualTypeOf<boolean>();
  expectTypeOf<Received['other']>().toEqualTypeOf<Received['item']>();
  expectTypeOf<Sent['item']['value']>().toEqualTypeOf<number>();
  expectTypeOf<Sent['other']>().toEqualTypeOf<Sent['item']>();
  const sent = { [itemField]: { [payloadField]: 1 }, other: { [payloadField]: 2 } };
  const received = { [itemField]: { [payloadField]: false }, other: { [payloadField]: true } };
  expect(SentOwner.safeParse(sent)).toEqual(decoded(sent));
  expect(ReceivedOwner.safeParse(received)).toEqual(decoded(received));
  for (const mixed of [
    { ...received, other: sent.other },
    { ...sent, other: received.other },
  ]) {
    expect(SentOwner.safeParse(mixed).success).toBe(false);
    expect(ReceivedOwner.safeParse(mixed).success).toBe(false);
  }
  expect(SentOwner.safeParse({ ...sent, other: { [payloadField]: byteOverflow } }).success).toBe(false);
});

it('binds the key validator to the serialized type of the same parameter', () => {
  const booleanMap = checkedMap(z.boolean(), z.enum(['true', 'false']));
  expectTypeOf<keyof z.output<typeof booleanMap>['values']>().toEqualTypeOf<'true' | 'false'>();
  expect(booleanMap.safeParse(genericMaps.booleans)).toEqual(decoded(genericMaps.booleans));
  // @ts-expect-error A boolean map cannot encode arbitrary strings as keys.
  checkedMap(z.boolean(), z.string());
  const fromArbitraryText = z.string().transform(() => 'true' as const);
  // @ts-expect-error A key transform must accept the serialized input as well as produce the serialized output.
  checkedMap(z.boolean(), fromArbitraryText);
  for (const schema of [GENERIC_MAP_HOLDER_DESERIALIZE_SCHEMA, GENERIC_MAP_HOLDER_SERIALIZE_SCHEMA]) {
    expect(schema.safeParse(genericMaps)).toEqual(decoded(genericMaps));
    for (const input of invalidGenericMaps) {
      expect(schema.safeParse(input).success).toBe(false);
    }
  }
});

it('runs only the first matching decoder for overlapping untagged alternatives', () => {
  const calls: string[] = [];
  function record(name: string) {
    return z.string().transform((input) => {
      calls.push(name);
      return name + input;
    });
  }
  const schema = overlapSchema(record('first'), record('second'));
  expect(schema.safeParse({ [payloadField]: '!' })).toEqual(decoded({ [payloadField]: 'first!' }));
  expect(calls).toEqual(['first']);
  expect(schema.safeParse({ [payloadField]: null }).success).toBe(false);
});

it('the set decoder accepts repetition and the serialized set is unique', () => {
  const sample = {
    branches: { [itemField]: { first: 3, second: 'ok' }, children: [] },
    names: ['a', 'b'],
    pair: { first: 3, second: 4 },
    response: { accepted: false, problem: { code: 'read', line: 4 } },
    wide: { [maxU64]: 1 },
  } satisfies z.output<typeof CHECKED_ROOT_SERIALIZE_SCHEMA>;
  const repeated = { ...sample, names: ['a', 'a'] };
  expect(CHECKED_ROOT_DESERIALIZE_SCHEMA.safeParse(repeated)).toEqual(decoded(repeated));
  expect(CHECKED_ROOT_SERIALIZE_SCHEMA.safeParse(repeated).success).toBe(false);
  for (const schema of [CHECKED_ROOT_DESERIALIZE_SCHEMA, CHECKED_ROOT_SERIALIZE_SCHEMA]) {
    expect(schema.safeParse(sample)).toEqual(decoded(sample));
    for (const [key, entry] of [
      ['0', zeroCount],
      [overflowU64, sequence.first],
      ['01', sequence.first],
      ['-1', sequence.first],
    ] as const) {
      expect(schema.safeParse({ ...sample, wide: { [key]: entry } }).success).toBe(false);
    }
  }
});

const crab = '\u{1F980}';
const currentRevision = 3;

it('wire constraints preserve exact ranges, lengths, required nulls, and brands', () => {
  type Parsed = z.output<typeof DOMAINS_SCHEMA>;
  // Only the decoder can add the brand to the raw key.
  type Wire = z.input<typeof DOMAINS_SCHEMA>;
  expectTypeOf<Wire['key']>().toEqualTypeOf<string>();
  const valid = {
    level: 4,
    ratio: 1,
    total: maxU64,
    delta: '-170141183460469231731687303715884105728',
    key: crab,
    symbol: crab,
    units: crab,
    items: [sequence.first, sequence.second, sequence.third],
    status: 'ready',
    revision: currentRevision,
    flags: { true: 1 },
    part: '42',
  } satisfies Omit<Wire, 'required'>;
  const input: Wire = { ...valid, required: null };
  expectTypeOf<Parsed['status']>().toEqualTypeOf<'ready'>();
  expectTypeOf<Parsed['revision']>().toEqualTypeOf<typeof currentRevision>();
  expectTypeOf<keyof Parsed['flags']>().toEqualTypeOf<'true'>();
  expectTypeOf<string>().not.toExtend<Parsed['key']>();
  expectTypeOf<Parsed['required']>().toEqualTypeOf<string | null>();
  const parsed = DOMAINS_SCHEMA.safeParse(input);
  expect(parsed.success).toBe(true);
  if (parsed.success) {
    expect(input).toEqual(parsed.data);
  }
  expect(DOMAINS_SCHEMA.safeParse(valid).success).toBe(false);
  expect(DOMAINS_SCHEMA.safeParse({ ...input, flags: {} }).success).toBe(true);
  for (const change of [
    { extra: true },
    { level: 0 },
    { level: 5 },
    { level: 1.5 },
    { ratio: null },
    { ratio: Number.NaN },
    { ratio: Number.POSITIVE_INFINITY },
    { ratio: -1 },
    { ratio: 2 },
    { key: '' },
    { key: `${crab}a` },
    { key: highSurrogate },
    { units: 'a' },
    { symbol: 'e\u0301' },
    { items: [] },
    { items: [sequence.first, sequence.first] },
    { items: [...input.items, sequence.fourth] },
    { items: [byteOverflow] },
    { status: 'other' },
    { revision: 4 },
    { delta: '-0' },
    { delta: '-170141183460469231731687303715884105729' },
    { delta: '170141183460469231731687303715884105728' },
    { flags: { false: 1 } },
    { flags: { true: 256 } },
    { part: '1' },
    { part: '256' },
  ]) {
    expect(DOMAINS_SCHEMA.safeParse({ ...input, ...change }).success).toBe(false);
  }
  for (const total of [overflowU64, '01', '-1', '1.5', '1e1', '']) {
    expect(DOMAINS_SCHEMA.safeParse({ ...input, total }).success).toBe(false);
  }
});

const zeroes = {
  signed8: 0,
  signed16: 0,
  signed32: 0,
  unsigned8: 0,
  unsigned16: 0,
  unsigned32: 0,
};
const limits = {
  signed8: { min: -128, max: 127 },
  signed16: { min: -32_768, max: 32_767 },
  signed32: { min: -2_147_483_648, max: 2_147_483_647 },
  unsigned8: { min: 0, max: 255 },
  unsigned16: { min: 0, max: 65_535 },
  unsigned32: { min: 0, max: 4_294_967_295 },
} satisfies Record<keyof typeof zeroes, { min: number; max: number }>;

const modes = [
  { mode: 'inferred', integers: inferredIntegers, textSchema: inferredText, forward: inferredForward },
  { mode: 'explicit', integers: explicitIntegers, textSchema: explicitText, forward: explicitForward },
];
for (const { mode, integers, textSchema, forward } of modes) {
  it(`${mode} preserves Rust integer domains`, () => {
    const zero = 0;
    const step = 1;
    const fraction = 0.5;
    for (const [field, { min, max }] of Object.entries(limits)) {
      for (const integer of [min, zero, max]) {
        const input = { ...zeroes, [field]: integer };
        expect(integers.safeParse(input)).toEqual(decoded(input));
      }
      for (const invalid of [min - step, max + step, fraction, NaN, Infinity, -Infinity, '0']) {
        const result = integers.safeParse({ ...zeroes, [field]: invalid });
        expect(result.success).toBe(false);
        if (!result.success) {
          expect(result.error.issues).toMatchObject([{ path: [field] }]);
        }
      }
    }
  });

  it(`${mode} validates Unicode scalar values in fields and map keys`, () => {
    const schema = textSchema;
    const base = { text: '', scalar: 'x', words: {}, scalars: {} };
    for (const scalar of ['a', '\u00E9', crab, '\u0000', '\uD7FF', '\uE000', '\u{10FFFF}']) {
      const text = `first ${scalar} last`;
      const input = { text, scalar, words: { [text]: 1 }, scalars: { [scalar]: 2 } };
      expect(schema.safeParse(input)).toEqual(decoded(input));
    }
    for (const text of ['', 'ab', 'e\u0301', `two ${crab}`]) {
      const input = { ...base, text, words: { [text]: 1 } };
      expect(schema.safeParse(input)).toEqual(decoded(input));
      expect(schema.safeParse({ ...base, scalar: text }).success).toBe(false);
      expect(schema.safeParse({ ...base, scalars: { [text]: 1 } }).success).toBe(false);
    }
    for (const invalid of [highSurrogate, lowSurrogate, `before${highSurrogate}after`, `${lowSurrogate}${highSurrogate}`]) {
      for (const field of ['text', 'scalar']) {
        expect(schema.safeParse({ ...base, [field]: invalid }).success).toBe(false);
      }
      for (const field of ['words', 'scalars']) {
        expect(schema.safeParse({ ...base, [field]: { [invalid]: 1 } }).success).toBe(false);
      }
    }
  });

  it(`${mode} validates forward and recursive references`, () => {
    const child = { [payloadField]: 255, children: [] };
    const input = { tree: { [payloadField]: 0, children: [child] } };
    expect(forward.safeParse(input)).toEqual(decoded(input));
    for (const invalid of [{ ...child, [payloadField]: byteOverflow }, { ...child, extra: true }, { [payloadField]: 2 }]) {
      const result = forward.safeParse({ tree: { [payloadField]: 0, children: [invalid] } });
      expect(result.success).toBe(false);
    }
  });
}

it('explicit schemas retain their TypeScript output through recursion and aliases', () => {
  type Output = z.output<typeof explicitForward>;
  expectTypeOf<Output['tree']['children'][number]['value']>().toEqualTypeOf<number>();
  expectTypeOf<{ tree: { [payloadField]: number; children: { [payloadField]: string; children: [] }[] } }>().not.toExtend<Output>();
  expectTypeOf<{ display: string; identifier: number }>().toExtend<ExplicitContact>();
  expectTypeOf<{ name: string; display: string; id: number }>().not.toExtend<ExplicitContact>();
  const input = { display: 'A', identifier: 1 };
  expect(explicitContactInput.safeParse(input)).toEqual(decoded(input));
  expect(explicitContactInput.safeParse({ ...input, name: 'A' }).success).toBe(false);
  expect(explicitContactInput.safeParse({ ...input, name: undefined }).success).toBe(false);
  expect(explicitContactOutput.safeParse(input).success).toBe(false);
});

it('schema names follow declarations through factories and recursive references', () => {
  const pair = { first: 'one', second: 'two' };
  expect(genericSchema().safeParse(pair)).toEqual(decoded(pair));
  const tree = { children: [{ children: [] }] };
  expect(RECURSIVE_SCHEMA.safeParse(tree)).toEqual(decoded(tree));
  expect(RECURSIVE_SCHEMA.safeParse({ children: [{}] }).success).toBe(false);
});

it('a closed record accepts independent aliases only on input', () => {
  const canonical = { name: 'A', id: 1, age: 9 };
  expect(CONTACT_SERIALIZE_SCHEMA.safeParse(canonical)).toEqual(decoded(canonical));
  expect(CONTACT_SERIALIZE_SCHEMA.safeParse({ display: 'A', id: 1, age: 9 }).success).toBe(false);
  expectTypeOf<{ display: string; id: number; years: number }>().toExtend<ContactInput>();
  expectTypeOf<{ name: string; id: number; age: number; years: number }>().not.toExtend<ContactInput>();
  for (const name of [{ name: 'A' }, { display: 'A' }] as const) {
    for (const id of [{ id: 1 }, { identifier: 1 }] as const) {
      const pair = { ...name, ...id };
      for (const input of [pair, { ...pair, age: 9 }, { ...pair, years: 9 }]) {
        expect(CONTACT_DESERIALIZE_SCHEMA.safeParse(input)).toEqual(decoded(input));
      }
    }
  }
  for (const invalid of [
    { ...canonical, display: 'A' },
    { ...canonical, years: 9 },
    { ...canonical, extra: true },
    { display: 'A', identifier: 1, years: 256 },
    { name: 'A' },
  ]) {
    expect(CONTACT_DESERIALIZE_SCHEMA.safeParse(invalid).success).toBe(false);
  }
});

it('the outer record controls unknown keys after flattening', () => {
  const record = { id: 1, [payloadField]: 'present' };
  expect(CLOSED_RECORD_SCHEMA.safeParse(record)).toEqual(decoded(record));
  expect(CLOSED_RECORD_SCHEMA.safeParse({ ...record, extra: true }).success).toBe(false);
  expect(CLOSED_RECORD_SCHEMA.safeParse({ id: 1 }).success).toBe(false);
  expect(OPEN_RECORD_SCHEMA.safeParse({ ...record, extra: true })).toEqual(decoded(record));
  expect(OPEN_RECORD_SCHEMA.safeParse({ ...record, [payloadField]: 1 }).success).toBe(false);
  expect(CLOSED_DETAILS_SCHEMA.safeParse(record).success).toBe(false);
});

it("tagged payloads share the tag's key space and keep their own boundaries", () => {
  const alias = { kind: 'Entry', label: 'A' } as const;
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse(alias)).toEqual(decoded(alias));
  expect(EVENT_SERIALIZE_SCHEMA.safeParse(alias).success).toBe(false);
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse({ ...alias, [payloadField]: 'A' }).success).toBe(false);
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse({ ...alias, extra: true }).success).toBe(false);
  const flat = { kind: 'Flattened', [payloadField]: 'A' } as const;
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse(flat)).toEqual(decoded(flat));
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse({ ...flat, extra: true }).success).toBe(false);
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse({ kind: 'Empty', extra: true }).success).toBe(false);
  const payload = { [payloadField]: 'A' };
  const extra = { ...payload, extra: true };
  const adjacent = { kind: 'Entry', payload } as const;
  expect(ADJACENT_SCHEMA.safeParse(adjacent)).toEqual(decoded(adjacent));
  expect(ADJACENT_SCHEMA.safeParse({ ...adjacent, extra: true }).success).toBe(false);
  expect(ADJACENT_SCHEMA.safeParse({ ...adjacent, payload: extra }).success).toBe(false);
  const tag = 'Entry';
  expect(EXTERNAL_SCHEMA.safeParse({ [tag]: payload }).success).toBe(true);
  expect(EXTERNAL_SCHEMA.safeParse({ [tag]: extra }).success).toBe(false);
  expect(UNTAGGED_SCHEMA.safeParse({ count: 255 }).success).toBe(true);
  expect(UNTAGGED_SCHEMA.safeParse({ count: 255, extra: true }).success).toBe(false);
});

// Explicit schema type arguments must always be backed by runtime schema arguments.
// @ts-expect-error A custom generic cannot silently retain the default string schema.
defaultPair<z.ZodNumber>();

const optionalText = 'optional_text' satisfies keyof WireTypes;
const charKeys = 'char_keys' satisfies keyof WireTypes;
const asciiKey = 'a';
const baseWire = { ...emptyMaps, character: 'x', [charKeys]: {} } satisfies WireTypes;

it('validates representative wire values and generic keys', () => {
  expect(RecursiveSchema.safeParse({ children: [{ children: [] }] }).success).toBe(true);
  expect(defaultPair().safeParse({ first: 'one', second: 'two' }).success).toBe(true);
  const input = {
    ...populatedMaps,
    character: supplementary,
    [optionalText]: null,
    [keyFields.strings]: { [asciiKey]: 'value' },
    [charKeys]: { [asciiKey]: 'value' },
  } satisfies WireTypes;
  expect(WireTypesSchema.safeParse(input)).toEqual(decoded(input));
  expect(GenericMapHolderSchema.safeParse(genericMaps).success).toBe(true);
  for (const invalid of invalidGenericMaps) {
    expect(GenericMapHolderSchema.safeParse(invalid).success).toBe(false);
  }
});

it('checks external tags independently of untagged fields with the same names', () => {
  expect(ExternalEnumSchema.safeParse(externalConflict).success).toBe(false);
  expect(ExternalEnumSchema.safeParse({ [variants.tuple]: [sequence.first, true, false] }).success).toBe(false);
  for (const [input, accepted] of contextualCases) {
    expect(ContextualExternalWrapperSchema.safeParse(input).success).toBe(accepted);
  }
  for (const [input, accepted] of mapWrapperCases) {
    expect(MapOnlyExternalWrapperSchema.safeParse(input).success).toBe(accepted);
  }
  for (const input of untaggedCases) {
    expect(UntaggedMatchingFieldSchema.safeParse(input).success).toBe(true);
  }
  const flattened = { id: 'id', inner: 'kept' };
  expect(OptionalFlattenSchema.safeParse(flattened)).toEqual(decoded(flattened));
  expect(OptionalFlattenSchema.safeParse({ ...flattened, inner: 1 }).success).toBe(false);
  expect(OptionalFlattenSchema.safeParse({ id: 'id', unrelated: 1 }).success).toBe(true);
});

it('checks declared __proto__ fields and retains them as own properties', () => {
  const parsed = ProtoFieldSchema.safeParse(protoField);
  expect(parsed).toEqual(decoded(protoField));
  if (parsed.success) {
    expect(Object.hasOwn(parsed.data, protoKey)).toBe(true);
    expect(Object.getPrototypeOf(parsed.data)).toBe(Object.prototype);
  }
  for (const invalid of [{}, { $proto: 'value' }, { [protoKey]: 1 }, { [protoKey]: null }]) {
    expect(ProtoFieldSchema.safeParse(invalid).success).toBe(false);
  }
  const without = { $proto: 'label' };
  const missing = OptionalProtoSchema.safeParse(without);
  expect(missing).toEqual(decoded(without));
  if (missing.success) {
    expect(Object.hasOwn(missing.data, protoKey)).toBe(false);
  }
  const { min, max } = limits.unsigned8;
  for (const payload of [min, max, null]) {
    const withField = { ...without, [protoKey]: payload };
    expect(OptionalProtoSchema.safeParse(withField)).toEqual(decoded(withField));
  }
  expect(OptionalProtoSchema.safeParse({ ...without, [protoKey]: 256 }).success).toBe(false);
  expect(OptionalProtoSchema.safeParse({ ...without, $$proto: 1 }).success).toBe(false);
});

it('rejects malformed and out-of-range integer keys', () => {
  const fields = [keyFields.integers, keyFields.newtypes] as const;
  expect(WireTypesSchema.safeParse({ ...baseWire, character: 'too long', [keyFields.integers]: { invalid: 'value' } }).success).toBe(false);
  for (const field of fields) {
    for (const key of ['0', '-2147483648', '2147483647']) {
      const input = { ...baseWire, [field]: { [key]: 'value' } };
      expect(WireTypesSchema.safeParse(input)).toEqual(decoded(input));
    }
    for (const key of ['invalid', '01', '-0', '+1', '1.5', overflowI32, '-2147483649']) {
      const invalid = WireTypesSchema.safeParse({ ...baseWire, [field]: { [key]: 'out of range' } });
      expect(invalid.success).toBe(false);
      if (!invalid.success) {
        expect(invalid.error.issues).toMatchObject([{ code: 'invalid_key', path: [field, key] }]);
      }
    }
  }
});

it('rejects lone UTF-16 surrogates in values and keys', () => {
  // A Rust string or character is valid UTF-8. A JavaScript string can contain a lone surrogate, so check both the property name and the value at that name.
  const input = {
    ...baseWire,
    character: supplementary,
    [optionalText]: null,
    [keyFields.strings]: { [asciiKey]: 'value' },
    [charKeys]: { [asciiKey]: 'value' },
  };
  for (const surrogate of [highSurrogate, lowSurrogate]) {
    expect(WireTypesSchema.safeParse({ ...input, character: surrogate }).success).toBe(false);
    expect(WireTypesSchema.safeParse({ ...input, [optionalText]: surrogate }).success).toBe(false);
    for (const field of [keyFields.strings, charKeys]) {
      expect(WireTypesSchema.safeParse({ ...input, [field]: { [asciiKey]: surrogate } }).success).toBe(false);
      expect(WireTypesSchema.safeParse({ ...input, [field]: { [surrogate]: 'value' } }).success).toBe(false);
    }
  }
  expect(WireTypesSchema.safeParse({ ...input, [optionalText]: undefined }).success).toBe(true);
});
