import {
  AllSkippedTupleVariantSchema,
  ContextualExternalWrapperSchema,
  CrossModuleFlattenedMapSchema,
  DangerousReferencedFlattenSchema,
  DefaultTupleSchema,
  EmptyObjectSchema,
  ExternalEnumSchema,
  FlattenSiblingEnumsSchema,
  FlattenedEnumNewtypeHolderSchema,
  FlattenedExternalMapSchema,
  FlattenedExternalOpenEnumSchema,
  FlattenedFiniteMapSchema,
  FlattenedMapEnumHolderSchema,
  FlattenedStringMapSchema,
  GenericFlattenHolderSchema,
  GenericMapHolderSchema,
  MapOnlyExternalWrapperSchema,
  NarrowFloatsSchema,
  NestedFlattenedMapSchema,
  OptionalFlattenSchema,
  OptionalFlattenedMapSchema,
  OptionalObjectSchema,
  OverlappingNestedFlattenedMapSchema,
  ProtoFieldSchema,
  RecursiveSchema,
  ReferencedFlattenSchema,
  UntaggedMatchingFieldSchema,
  WireConstraintsSchema,
  WireTypesSchema,
  AlternatingSchema as alternatingSchema,
  FlattenedExternalGenericSchema as flattenedExternalGenericSchema,
  GenericMapSchema as genericMapSchema,
  GenericSchema as genericSchema,
  KeyedDefaultSchema as keyedDefaultSchema,
} from './generated/bindings';
import type { GenericSchema, InferInput, InferOutput } from 'valibot';
import { LowLevelInlineSchema, LowLevelRecordSchema, LowLevelReferenceSchema } from './generated/low-level';
import {
  alternatingKeys,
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
  overflowI32,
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
import { partial, pipe, record, safeParse, string, transform } from 'valibot';
import { AdaptedManualNamespaceTypeSchema } from './generated/namespaces-manual';
import { ManualNestedSchema } from './generated/manual-files';
import type { WireTypes } from './generated/bindings';
import { deepStrictEqual } from 'node:assert/strict';

it('applies map key validators in defaults and at alternating depths', () => {
  const rows = keyedDefaultSchema();
  expect(safeParse(rows, selectedRows)).toMatchObject({ success: true, output: selectedRows });
  expect(safeParse(rows, wrongRows).success).toBe(false);
  const levels = alternatingSchema();
  expect(safeParse(levels, alternatingKeys)).toMatchObject({ success: true, output: alternatingKeys });
  for (const input of wrongLevels) {
    expect(safeParse(levels, input).success).toBe(false);
  }
});

it('checks the same Rust constraints on fields and record keys', () => {
  expect(safeParse(WireConstraintsSchema, wireConstraints)).toMatchObject({ success: true, output: wireConstraints });
  type Output = InferOutput<typeof WireConstraintsSchema>;
  expectTypeOf<Output['active']>().toEqualTypeOf<true>();
  expectTypeOf<Output['ratio']>().toEqualTypeOf<number>();
  for (const input of invalidConstraints) {
    expect(safeParse(WireConstraintsSchema, input).success).toBe(false);
  }
});

const transformingNumber = pipe(string(), transform(Number));
const transformingGeneric = genericSchema(transformingNumber);
const lowercaseKey = pipe(
  string(),
  transform((key) => key.toLowerCase()),
);
const lowercaseMap = genericMapSchema(string(), lowercaseKey);
const transformingInput: InferInput<typeof transformingGeneric> = {
  first: '1',
  second: '2',
};
const transformingOutput: InferOutput<typeof transformingGeneric> = {
  first: 1,
  second: 2,
};
// @ts-expect-error The input uses strings even though the validator outputs numbers.
const invalidTransformingInput: InferInput<typeof transformingGeneric> = transformingOutput;

// Adapted object schemas intentionally expose only generic schema metadata.
// @ts-expect-error Object combinators require a real Valibot ObjectSchema with entries metadata.
partial(EmptyObjectSchema);

const fixedArray = 'fixed_array' satisfies keyof WireTypes;
const validWire: WireTypes = {
  character: 'x',
  floating: null,
  [fixedArray]: [sequence.first, sequence.second],
  tuple: ['value', true],
  ...emptyMaps,
};

// Explicit schema type arguments must always be backed by runtime schema arguments.
// @ts-expect-error A custom generic cannot silently retain the default string schema.
genericSchema<GenericSchema<number>>();

it('validates primitive, recursive, and generic wire values', () => {
  expect(safeParse(RecursiveSchema, { children: [{ children: [] }] }).success).toBe(true);
  expect(safeParse(genericSchema(), { first: 'one', second: 'two' }).success).toBe(true);
  expect(safeParse(genericSchema(), { first: supplementary, second: 'value' }).success).toBe(true);
  const sample = { ...validWire, ...populatedMaps, character: supplementary } satisfies WireTypes;
  expect(safeParse(WireTypesSchema, sample)).toMatchObject({ success: true, output: sample });
  expect(safeParse(GenericMapHolderSchema, genericMaps).success).toBe(true);
  for (const input of invalidGenericMaps) {
    expect(safeParse(GenericMapHolderSchema, input).success).toBe(false);
  }
});

it('distinguishes the input and output of a transforming validator', () => {
  expectTypeOf<typeof transformingInput>().not.toExtend<typeof transformingOutput>();
  expect(safeParse(transformingGeneric, transformingInput)).toMatchObject({ success: true, output: transformingOutput });
  expect(safeParse(transformingGeneric, invalidTransformingInput).success).toBe(false);
  const upper = 'UPPER';
  const parsed = safeParse(lowercaseMap, { values: { [upper]: 'first', upper: 'last' } });
  expect(parsed.success).toBe(true);
  if (parsed.success) {
    expect(parsed.output).toEqual({ values: { upper: 'last' } });
  }
});

it('validates the selected external tag and payload together', () => {
  expect(safeParse(ExternalEnumSchema, externalConflict).success).toBe(false);
  expect(safeParse(ExternalEnumSchema, { [variants.tuple]: [sequence.first, true, false] }).success).toBe(false);
  for (const [input, accepted] of contextualCases) {
    expect(safeParse(ContextualExternalWrapperSchema, input).success).toBe(accepted);
  }
  for (const [input, accepted] of mapWrapperCases) {
    expect(safeParse(MapOnlyExternalWrapperSchema, input).success).toBe(accepted);
  }
  for (const input of untaggedCases) {
    expect(safeParse(UntaggedMatchingFieldSchema, input).success).toBe(true);
  }
});

it('distinguishes absent optional fields from malformed values', () => {
  const input = { id: 'id', inner: 'kept' };
  const parsed = safeParse(OptionalFlattenSchema, input);
  expect(parsed.success).toBe(true);
  if (parsed.success) {
    expect(parsed.output).toEqual(input);
  }
  expect(safeParse(OptionalFlattenSchema, { ...input, inner: 1 }).success).toBe(false);
  expect(safeParse(OptionalFlattenSchema, { id: 'id', unrelated: 1 }).success).toBe(true);
  expect(safeParse(EmptyObjectSchema, []).success).toBe(false);
  expect(safeParse(EmptyObjectSchema, new Date()).success).toBe(false);
  expect(safeParse(OptionalObjectSchema, []).success).toBe(false);
  for (const fields of [{}, { [payloadField]: null }]) {
    const result = safeParse(OptionalObjectSchema, fields);
    expect(result.success).toBe(true);
    if (result.success) {
      expect(result.output).toEqual(fields);
    }
  }
  expect(safeParse(OptionalObjectSchema, { [payloadField]: undefined }).success).toBe(false);
  expect(safeParse(ReferencedFlattenSchema, { id: 'id', [variants.first]: { [payloadField]: 1 } }).success).toBe(true);
});

// Each sibling contributes one required key to the flattened object. The two choices are independent.
const leftTags = ['A', 'C'] as const;
const rightTags = ['B', 'D'] as const;
const [tagA, tagC] = leftTags;
const [tagB, tagD] = rightTags;

it('combines one variant from each flattened enum', () => {
  for (const left of leftTags) {
    for (const right of rightTags) {
      expect(safeParse(FlattenSiblingEnumsSchema, { [left]: null, [right]: null }).success).toBe(true);
    }
  }
  const pair = { [tagA]: null, [tagB]: null };
  for (const extra of [tagC, tagD, 'extra']) {
    expect(safeParse(FlattenSiblingEnumsSchema, { ...pair, [extra]: null }).success).toBe(false);
  }
  for (const tag of [tagA, tagB]) {
    expect(safeParse(FlattenedEnumNewtypeHolderSchema, { id: 1, [tag]: null }).success).toBe(true);
  }
  expect(safeParse(FlattenedEnumNewtypeHolderSchema, { id: 1, ...pair }).success).toBe(false);
  expect(safeParse(FlattenedEnumNewtypeHolderSchema, { id: 1, extra: null }).success).toBe(false);
  expect(safeParse(AllSkippedTupleVariantSchema, { [tagA]: [] }).success).toBe(true);
  expect(safeParse(AllSkippedTupleVariantSchema, tagA).success).toBe(false);
});

const wireA = 'wire_a';
const wireId = 'wire_id';
const withExtra = { id: 1, extra: 'ok' };
const invalidExtra = { ...withExtra, extra: 2 };

it('keeps fixed fields outside the flattened map validator', () => {
  const parsed = safeParse(FlattenedStringMapSchema, withExtra);
  expect(parsed.success).toBe(true);
  if (parsed.success) {
    deepStrictEqual(parsed.output, withExtra);
  }
  expect(safeParse(FlattenedStringMapSchema, { id: 1 }).success).toBe(true);
  expect(safeParse(FlattenedStringMapSchema, { ...withExtra, id: '1' }).success).toBe(false);
  expect(safeParse(FlattenedStringMapSchema, invalidExtra).success).toBe(false);
  const input = { ...withExtra, [wireA]: null };
  const external = safeParse(FlattenedExternalMapSchema, input);
  expect(external.success).toBe(true);
  if (external.success) {
    deepStrictEqual(external.output, input);
  }
  expect(safeParse(FlattenedExternalMapSchema, { id: 1, [tagB]: null, other: 'ok' }).success).toBe(true);
  for (const invalid of [{ ...input, extra: 2 }, { id: 1, [wireA]: null, [tagB]: null }, withExtra, { ...input, [wireA]: 'wrong' }]) {
    expect(safeParse(FlattenedExternalMapSchema, invalid).success).toBe(false);
  }
});

it('checks flattened maps with open, generic, and finite key sets', () => {
  const input = { [wireA]: null, kind: 'WithMap', extra: 'ok' };
  const open = safeParse(FlattenedExternalOpenEnumSchema, input);
  expect(open.success).toBe(true);
  if (open.success) {
    deepStrictEqual(open.output, input);
  }
  expect(safeParse(FlattenedExternalOpenEnumSchema, { ...input, extra: 2 }).success).toBe(false);
  expect(safeParse(FlattenedExternalOpenEnumSchema, { [wireA]: null, [tagB]: null, kind: input.kind }).success).toBe(false);

  const schema = flattenedExternalGenericSchema(record(string(), string()));
  const genericInput = { [wireA]: null, extra: 'ok' };
  const generic = safeParse(schema, genericInput);
  expect(generic.success).toBe(true);
  if (generic.success) {
    deepStrictEqual(generic.output, genericInput);
  }
  expect(safeParse(schema, { ...genericInput, extra: 2 }).success).toBe(false);

  const finiteInput = { [wireId]: 1, [variants.first]: 'ok' };
  const finite = safeParse(FlattenedFiniteMapSchema, finiteInput);
  expect(finite.success).toBe(true);
  if (finite.success) {
    deepStrictEqual(finite.output, finiteInput);
  }
  expect(safeParse(FlattenedFiniteMapSchema, { [wireId]: 1, [variants.third]: 'no' }).success).toBe(false);
  expect(safeParse(FlattenedFiniteMapSchema, { ...finiteInput, [wireId]: '1' }).success).toBe(false);
});

it('applies the enclosing declaration to nested maps', () => {
  expect(safeParse(OptionalFlattenedMapSchema, { id: 1 }).success).toBe(true);
  expect(safeParse(OptionalFlattenedMapSchema, withExtra).success).toBe(true);
  // Serde may treat an invalid optional flattened map as absent and ignore its unknown entries.
  expect(safeParse(OptionalFlattenedMapSchema, invalidExtra).success).toBe(true);
  for (const [input, accepted] of [
    [withExtra, true],
    [invalidExtra, false],
  ] as const) {
    expect(safeParse(GenericFlattenHolderSchema, { [payloadField]: input }).success).toBe(accepted);
    expect(safeParse(CrossModuleFlattenedMapSchema, input).success).toBe(accepted);
    expect(safeParse(NestedFlattenedMapSchema, { ...input, name: 'name' }).success).toBe(accepted);
    expect(safeParse(OverlappingNestedFlattenedMapSchema, input).success).toBe(accepted);
    expect(safeParse(FlattenedMapEnumHolderSchema, { ...input, kind: tagA }).success).toBe(accepted);
  }
});

it('applies defaults to omitted tuple entries only', () => {
  const required = [sequence.first] satisfies [number];
  const parsed = safeParse(DefaultTupleSchema, required);
  expect(parsed.success).toBe(true);
  if (parsed.success) {
    expect(parsed.output).toEqual(required);
  }
  expect(safeParse(DefaultTupleSchema, [...required, undefined]).success).toBe(false);
});

it('rejects invalid primitive wire values', () => {
  const tooMany = [...validWire[fixedArray], sequence.third];
  const extraElement = ['value', true, false];
  for (const invalid of [
    { character: 'too long', [keyFields.integers]: { invalid: 'value' } },
    { [keyFields.integers]: { [overflowI32]: 'out of range' } },
    { character: highSurrogate, floating: Infinity, [fixedArray]: tooMany, tuple: extraElement, [keyFields.strings]: [] },
    { floating: Infinity },
    { [fixedArray]: tooMany },
    { tuple: extraElement },
    { [keyFields.strings]: [] },
  ]) {
    expect(safeParse(WireTypesSchema, { ...validWire, ...invalid }).success).toBe(false);
  }
  for (const surrogate of [highSurrogate, lowSurrogate]) {
    expect(safeParse(WireTypesSchema, { ...validWire, character: surrogate }).success).toBe(false);
    expect(safeParse(genericSchema(), { first: surrogate, second: 'value' }).success).toBe(false);
    expect(safeParse(WireTypesSchema, { ...validWire, [keyFields.strings]: { [surrogate]: 'value' } }).success).toBe(false);
  }
  expect(safeParse(WireTypesSchema, { ...validWire, [keyFields.strings]: { [supplementary]: 'value' } }).success).toBe(true);
  const largestSingle = 3.4028235e38;
  const outOfRange = 3.4028236e38;
  expect(safeParse(NarrowFloatsSchema, { single: largestSingle }).success).toBe(true);
  expect(safeParse(NarrowFloatsSchema, { single: outOfRange }).success).toBe(false);
});

const reservedKeys = { [protoKey]: 'proto', constructor: 'constructor', prototype: 'prototype' };

it('retains prototype-sensitive fields on direct and flattened records', () => {
  const proto = safeParse(ProtoFieldSchema, protoField);
  expect(proto.success).toBe(true);
  if (proto.success) {
    expect(proto.output).toEqual(protoField);
    expect(Object.hasOwn(proto.output, protoKey)).toBe(true);
  }
  expect(safeParse(ProtoFieldSchema, {}).success).toBe(false);
  const flattened = { ...reservedKeys, [variants.first]: { [payloadField]: 1 } };
  const parsed = safeParse(DangerousReferencedFlattenSchema, flattened);
  expect(parsed.success).toBe(true);
  if (parsed.success) {
    expect(parsed.output).toEqual(flattened);
  }
});

it('preserves and validates prototype-sensitive map keys', () => {
  const wire = { ...validWire, [keyFields.strings]: reservedKeys };
  const parsed = safeParse(WireTypesSchema, wire);
  expect(parsed.success).toBe(true);
  if (parsed.success) {
    expect(parsed.output[keyFields.strings]).toEqual(reservedKeys);
  }
  for (const key of Object.keys(reservedKeys)) {
    expect(safeParse(WireTypesSchema, { ...wire, [keyFields.strings]: { [key]: 1 } }).success).toBe(false);
  }
});

it('composes low-level schemas with the public runtime helpers', () => {
  const input = { [protoKey]: 'proto', constructor: 'constructor' };
  for (const schema of [LowLevelInlineSchema, LowLevelRecordSchema]) {
    const parsed = safeParse(schema, input);
    expect(parsed.success).toBe(true);
    if (parsed.success) {
      expect(parsed.output).toEqual(input);
    }
  }
  expect(safeParse(LowLevelInlineSchema, { [highSurrogate]: 'value' }).success).toBe(false);
  expect(safeParse(LowLevelReferenceSchema, {}).success).toBe(true);
  expect(safeParse(LowLevelReferenceSchema, []).success).toBe(false);
});

it('initializes manual namespace exports before framework adapters', () => {
  expect(safeParse(AdaptedManualNamespaceTypeSchema, 'value')).toMatchObject({ success: true, output: 'value' });
});

it('resolves manual file aliases from the runtime module', () => {
  expect(safeParse(ManualNestedSchema, 'value')).toMatchObject({ success: true, output: 'value' });
});
