import { describe, expect, test } from 'bun:test';
import * as inferred from '../../.runtime-fixtures/inferred';
import * as explicit from '../../.runtime-fixtures/schemas';

const {
  AliasGroups_DeserializeSchema,
  AliasGroups_SerializeSchema,
  ClosedOuterSchema,
  IntegerDomainsSchema,
  FirstRecordSchema,
  LooseRecordSchema,
  OpenOuterSchema,
  RecursiveRecordSchema,
  StrictAliases_DeserializeSchema,
  StrictAliases_SerializeSchema,
  StrictAdjacentSchema,
  StrictExternalSchema,
  StrictRecordSchema,
  StrictTaggedSchema,
  StrictUntaggedSchema,
  TaggedAliases_DeserializeSchema,
  TaggedAliases_SerializeSchema,
} = explicit;

const zeroes = {
  signed8: 0, signed16: 0, signed32: 0,
  unsigned8: 0, unsigned16: 0, unsigned32: 0,
};

describe('Rust integer domains', () => {
  const limits = [
    ['signed8', -128, 127], ['signed16', -32768, 32767],
    ['signed32', -2147483648, 2147483647], ['unsigned8', 0, 255],
    ['unsigned16', 0, 65535], ['unsigned32', 0, 4294967295],
  ] as const;

  for (const [field, minimum, maximum] of limits) {
    test(`${field} accepts its endpoints and rejects fractional and out-of-domain values`, () => {
      for (const value of [minimum, 0, maximum]) {
        const input = { ...zeroes, [field]: value };
        const result = IntegerDomainsSchema.safeParse(input);
        expect(result).toEqual({ success: true, data: input });
      }
      for (const value of [minimum - 1, maximum + 1, 0.5, NaN, Infinity, -Infinity, '0']) {
        const result = IntegerDomainsSchema.safeParse({ ...zeroes, [field]: value });
        expect(result.success).toBe(false);
        if (!result.success) expect(result.error.issues).toContainEqual(expect.objectContaining({ path: [field] }));
      }
    });
  }
});

const validScalars = ['a', 'é', '🦀', '\u0000', '\uD7FF', '\uE000', '\u{10FFFF}'];
const stringsOnly = ['', 'ab', 'e\u0301', 'two 🦀'];
const malformed = ['\uD800', '\uDC00', 'before\uD800after', 'left\uDFFFright', '\uDC00\uD800'];

for (const [mode, { TextDomainsSchema, TextKeysSchema }] of [['inferred', inferred], ['explicit', explicit]] as const) {
  describe(mode, () => {
    test('Rust text and char preserve Unicode scalar semantics', () => {
      for (const scalar of validScalars) {
        const input = { text: `first ${scalar} last`, scalar };
        expect(TextDomainsSchema.safeParse(input)).toEqual({ success: true, data: input });
      }
      for (const text of stringsOnly) {
        const input = { text, scalar: 'a' };
        expect(TextDomainsSchema.safeParse(input)).toEqual({ success: true, data: input });
      }
      for (const scalar of [...stringsOnly, ...malformed]) {
        expect(TextDomainsSchema.safeParse({ text: 'valid', scalar }).success).toBe(false);
      }
      for (const text of malformed) {
        expect(TextDomainsSchema.safeParse({ text, scalar: 'a' }).success).toBe(false);
      }
    });

    test('map keys enforce the same Unicode domains as their Rust values', () => {
      const valid = {
        words: Object.fromEntries([...validScalars, ...stringsOnly].map(key => [key, 1])),
        scalars: Object.fromEntries(validScalars.map(key => [key, 2])),
      };
      expect(TextKeysSchema.safeParse(valid)).toEqual({ success: true, data: valid });
      for (const key of malformed) {
        expect(TextKeysSchema.safeParse({ ...valid, words: { [key]: 1 } }).success).toBe(false);
      }
      for (const key of [...stringsOnly, ...malformed]) {
        expect(TextKeysSchema.safeParse({ ...valid, scalars: { [key]: 1 } }).success).toBe(false);
      }
    });
  });
}

test('declared strict objects reject additional keys without restricting ordinary objects', () => {
  const input = { value: 'present', maybe: null };
  expect(StrictRecordSchema.safeParse(input)).toEqual({ success: true, data: input });
  expect(StrictRecordSchema.safeParse({ ...input, unexpected: true }).success).toBe(false);
  expect(LooseRecordSchema.safeParse({ value: 'present', ignored: true })).toEqual({ success: true, data: { value: 'present' } });
});

test('only the outer record closes a flattened object', () => {
  const closed = { id: 1, value: 'present' };
  expect(ClosedOuterSchema.safeParse(closed)).toEqual({ success: true, data: closed });
  expect(ClosedOuterSchema.safeParse({ ...closed, extra: 1 }).success).toBe(false);
  expect(ClosedOuterSchema.safeParse({ id: 1 }).success).toBe(false);
  const open = { ...closed, maybe: null };
  expect(OpenOuterSchema.safeParse({ ...open, extra: 1 })).toEqual({ success: true, data: open });
  expect(OpenOuterSchema.safeParse({ ...open, maybe: 1 }).success).toBe(false);
});

test('strict enum representations retain their complete field boundaries', () => {
  const internal = { kind: 'Value', value: 'present' };
  expect(StrictTaggedSchema.safeParse(internal)).toEqual({ success: true, data: internal });
  expect(StrictTaggedSchema.safeParse({ ...internal, unexpected: true }).success).toBe(false);
  expect(StrictTaggedSchema.safeParse({ kind: 'Empty', unexpected: true }).success).toBe(false);

  const adjacent = { kind: 'Value', payload: { value: 'present' } };
  expect(StrictAdjacentSchema.safeParse(adjacent)).toEqual({ success: true, data: adjacent });
  expect(StrictAdjacentSchema.safeParse({ ...adjacent, unexpected: true }).success).toBe(false);
  expect(StrictAdjacentSchema.safeParse({ kind: 'Value', payload: { value: 'present', unexpected: true } }).success).toBe(false);

  const external = { Value: { value: 'present' } };
  expect(StrictExternalSchema.safeParse(external)).toEqual({ success: true, data: external });
  expect(StrictExternalSchema.safeParse({ ...external, unexpected: true }).success).toBe(false);
  expect(StrictExternalSchema.safeParse({ Value: { value: 'present', unexpected: true } }).success).toBe(false);

  expect(StrictUntaggedSchema.safeParse({ count: 255 })).toEqual({ success: true, data: { count: 255 } });
  expect(StrictUntaggedSchema.safeParse({ count: 255, unexpected: true }).success).toBe(false);
  expect(StrictUntaggedSchema.safeParse({ count: 256 }).success).toBe(false);
});

test('strict aliases preserve direction and reject duplicate or undeclared keys', () => {
  const primary = { name: 'present', id: 1 };
  const alias = { displayName: 'present', id: 1 };
  expect(StrictAliases_SerializeSchema.safeParse(primary)).toEqual({ success: true, data: primary });
  expect(StrictAliases_SerializeSchema.safeParse(alias).success).toBe(false);
  expect(StrictAliases_DeserializeSchema.safeParse(primary)).toEqual({ success: true, data: primary });
  expect(StrictAliases_DeserializeSchema.safeParse(alias)).toEqual({ success: true, data: alias });
  expect(StrictAliases_DeserializeSchema.safeParse({ ...primary, displayName: 'duplicate' }).success).toBe(false);
  expect(StrictAliases_DeserializeSchema.safeParse({ ...alias, unexpected: true }).success).toBe(false);
  expect(StrictAliases_DeserializeSchema.safeParse({ id: 1 }).success).toBe(false);
});

test('an internal tag and aliased payload share one closed key space', () => {
  const primary = { kind: 'Entry', value: 'present' };
  const alias = { kind: 'Entry', label: 'present' };
  expect(TaggedAliases_SerializeSchema.safeParse(primary)).toEqual({ success: true, data: primary });
  expect(TaggedAliases_SerializeSchema.safeParse(alias).success).toBe(false);
  expect(TaggedAliases_DeserializeSchema.safeParse(alias)).toEqual({ success: true, data: alias });
  expect(TaggedAliases_DeserializeSchema.safeParse({ ...primary, label: 'duplicate' }).success).toBe(false);
  expect(TaggedAliases_DeserializeSchema.safeParse({ ...alias, extra: 1 }).success).toBe(false);
  expect(TaggedAliases_DeserializeSchema.safeParse({ ...alias, kind: 'Other' }).success).toBe(false);
  const flattened = { kind: 'Flattened', value: 'present' };
  expect(TaggedAliases_DeserializeSchema.safeParse(flattened)).toEqual({ success: true, data: flattened });
  expect(TaggedAliases_DeserializeSchema.safeParse({ ...flattened, extra: 1 }).success).toBe(false);
  expect(TaggedAliases_DeserializeSchema.safeParse({ kind: 'Flattened', label: 'wrong variant' }).success).toBe(false);
});

test('forward and recursive named references resolve without eager initialization', () => {
  const forward = { later: { value: 'present' } };
  expect(FirstRecordSchema.safeParse(forward)).toEqual({ success: true, data: forward });
  expect(FirstRecordSchema.safeParse({ later: { value: 'present', unexpected: true } }).success).toBe(false);
  const recursive = { value: 1, children: [{ value: 2, children: [] }] };
  expect(RecursiveRecordSchema.safeParse(recursive)).toEqual({ success: true, data: recursive });
  expect(RecursiveRecordSchema.safeParse({ value: 1, children: [{ value: 256, children: [] }] }).success).toBe(false);
});

test('independent alias groups accept one spelling per field and preserve optionality', () => {
  for (const first of ['first', 'firstName', 'given']) {
    for (const last of ['last', 'lastName']) {
      const pair = { [first]: 'Ada', [last]: 'Lovelace' };
      for (const input of [pair, { ...pair, age: 36 }, { ...pair, ageYears: 36 }]) {
        expect(AliasGroups_DeserializeSchema.safeParse(input)).toEqual({ success: true, data: input });
      }
      for (const invalid of [
        { ...pair, [first === 'first' ? 'given' : 'first']: 'duplicate' },
        { ...pair, [last === 'last' ? 'lastName' : 'last']: 'duplicate' },
        { ...pair, age: 36, ageYears: 36 },
        { ...pair, ageYears: 256 },
        { ...pair, unknown: true },
      ]) {
        expect(AliasGroups_DeserializeSchema.safeParse(invalid).success).toBe(false);
      }
    }
  }
  const canonical = { first: 'Ada', last: 'Lovelace', age: 36 };
  expect(AliasGroups_SerializeSchema.safeParse(canonical)).toEqual({ success: true, data: canonical });
  expect(AliasGroups_SerializeSchema.safeParse({ ...canonical, firstName: 'Ada' }).success).toBe(false);
  expect(AliasGroups_DeserializeSchema.safeParse({ firstName: 'Ada' }).success).toBe(false);
});
