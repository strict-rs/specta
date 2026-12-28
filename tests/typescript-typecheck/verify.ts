// Type-level verification for the TypeScript exporter's map-key rendering.
//
// Every map key must be a valid TypeScript `PropertyKey`, and a key or value of the wrong shape must be rejected. Regression coverage for https://github.com/specta-rs/specta/issues/594.
import type { GenericKeyMap, MaybeValidKey, WireMapTypes } from './generated/bindings';
import type { LosslessMapTypes } from './generated/lossless';

// Pass fresh object literals directly so both compilers check excess properties. An unused local could satisfy @ts-expect-error even if the map accepted the input.
declare function expectType<T>(first: T, ...others: readonly T[]): void;

// Use the same wire keys on both sides of each value check. The largest u64 would lose precision as a JavaScript number.
const floatKey = '1.5';
const integerKey = '1';
const nestedKey = '2.5';
const maxU64 = '18446744073709551615';
const namedWrapper = 'named_wrapper';
const genericWrapper = 'generic_wrapper';

type FloatKeys = WireMapTypes['floats'];
type IntegerKeys = WireMapTypes['integers'];
type BooleanKeys = WireMapTypes['booleans'];
type NestedKeys = WireMapTypes['nested'];
type NamedWrapperKeys = WireMapTypes[typeof namedWrapper];

// Every map-key shape is a valid TypeScript property key.
expectType<WireMapTypes>({
  floats: { [floatKey]: 'x' },
  integers: { [integerKey]: 'x' },
  booleans: { true: 'x', false: 'y' },
  nested: { outer: { [nestedKey]: 'x' } },
  [namedWrapper]: { key: 'x' },
});

// Float keys drop the value-shaped `number | null` branch.
expectType<FloatKeys>({ [floatKey]: 'x' });
// @ts-expect-error a float-keyed map's values must be strings
expectType<FloatKeys>({ [floatKey]: 1 });

// Integer keys keep their existing `number` rendering.
expectType<IntegerKeys>({ [integerKey]: 'x' });
// @ts-expect-error a number-keyed map rejects non-numeric keys
expectType<IntegerKeys>({ abc: 'x' });

// Boolean keys are the stringified `"true" | "false"` literals.
expectType<BooleanKeys>({}, { true: 'x' }, { false: 'y' });
// @ts-expect-error a boolean-keyed map only accepts `true`/`false` keys
expectType<BooleanKeys>({ maybe: 'x' });

// Nested maps route the inner key through the key path too.
expectType<NestedKeys>({ outer: { [nestedKey]: 'x' } });
// @ts-expect-error a nested map's inner values must be strings
expectType<NestedKeys>({ outer: { [nestedKey]: 1 } });

// A concrete named wrapper keeps its own name (which resolves to `string`).
expectType<NamedWrapperKeys>({ key: 'x' });
expectType<MaybeValidKey<string>>('x');

// A generic key is locally constrained to `PropertyKey`.
expectType<GenericKeyMap<string>>({
  generic: { key: 'x' },
  [genericWrapper]: { key: 'x' },
});
const numericKey = 1;
expectType<GenericKeyMap<number>>({
  generic: { [numericKey]: 'x' },
  [genericWrapper]: { [numericKey]: 'x' },
});
declare const symbolKey: unique symbol;
expectType<GenericKeyMap<symbol>>({
  generic: { [symbolKey]: 'x' },
  [genericWrapper]: { [symbolKey]: 'x' },
});
// @ts-expect-error `symbol & PropertyKey` is `symbol`, not a string key
expectType<GenericKeyMap<symbol>>({ generic: { key: 'x' }, [genericWrapper]: {} });

// The local `K & PropertyKey` constraint does not stop a non-key
// instantiation collapsing: `boolean & PropertyKey` is `never`, so the map is
// an empty object type and accepts any object. Documented so the limitation
// cannot change silently.
expectType<GenericKeyMap<boolean>>({
  generic: { key: 'x' },
  [genericWrapper]: {},
});

// Wide-integer keys under `enable_lossless_bigints()` are lexical string keys,
// not `bigint`.
expectType<LosslessMapTypes>({
  wide: { [maxU64]: 'x' },
  floats: { [floatKey]: 'x' },
});
// @ts-expect-error a wide-integer-keyed map's values must be strings
expectType<LosslessMapTypes['wide']>({ [maxU64]: 1 });

// Both `'x'` and `string | boolean` would accept the string examples and reject the numbers above. Check the full key and value types independently of those examples.
type Accepts<Shape> = <Candidate>(input: Candidate) => Candidate extends Shape ? true : false;
type Equal<Left, Right> = Accepts<Left> extends Accepts<Right> ? true : false;
type Expect<Condition extends true> = Condition;

// Comparing the objects alone can miss a change from a numeric index to a string index. Check the key set of each map before comparing its properties.
type SameMap<Actual, Expected> = Equal<keyof Actual, keyof Expected> extends true ? Equal<Actual, Expected> : false;
type GenericMapsMatch<Input, Key extends PropertyKey> =
  SameMap<GenericKeyMap<Input>['generic'], Record<Key, string>> extends true
    ? SameMap<GenericKeyMap<Input>[typeof genericWrapper], Record<Key, string>>
    : false;

export type MapKeyAssertions = [
  Expect<SameMap<FloatKeys, Record<number, string>>>,
  Expect<SameMap<IntegerKeys, Record<number, string>>>,
  Expect<SameMap<BooleanKeys, Partial<Record<'true' | 'false', string>>>>,
  // Either key may be absent. A present key must still have a string value.
  Expect<Equal<Required<BooleanKeys>, Record<'true' | 'false', string>>>,
  Expect<SameMap<NestedKeys, Record<string, Record<number, string>>>>,
  Expect<SameMap<NestedKeys[string], Record<number, string>>>,
  Expect<SameMap<NamedWrapperKeys, Record<string, string>>>,
  Expect<Equal<MaybeValidKey<string>, string>>,
  Expect<GenericMapsMatch<string, string>>,
  Expect<GenericMapsMatch<number, number>>,
  Expect<GenericMapsMatch<symbol, symbol>>,
  Expect<GenericMapsMatch<boolean, never>>,
  Expect<SameMap<LosslessMapTypes['wide'], Record<string, string>>>,
  Expect<SameMap<LosslessMapTypes['floats'], Record<number, string>>>,
];
