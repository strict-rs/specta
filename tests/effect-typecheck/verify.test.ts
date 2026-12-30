import {
  AliasedSchema,
  ComplexSchema,
  CycleASchema,
  DefaultedKeyMapSchema,
  FlattenedSchema,
  MutualASchema,
  MutualBSchema,
  NodeSchema,
  OptionalFieldsSchema,
  OptionalFlattenSchema,
  OptionalMapFlattenSchema,
  ProtoFieldSchema,
  UserSchema,
  WireConstraintsSchema,
  AlternatingSchema as alternatingSchema,
  BucketsSchema as bucketsSchema,
  ChainedMapSchema as chainedMapSchema,
  DefaultCycleASchema as defaultCycleASchema,
  DefaultsSchema as defaultsSchema,
  ExpressionSchema as expressionSchema,
  GenericMapDefaultSchema as genericMapDefaultSchema,
  GenericMapSchema as genericMapSchema,
  GenericSchema as genericSchema,
  KeyedDefaultSchema as keyedDefaultSchema,
  MessageSchema as messageSchema,
  TreeSchema as treeSchema,
} from './generated/bindings';
import { Context, Effect, Result, Schema, SchemaGetter } from 'effect';
import { UserSchema as FileUserSchema, ExpressionSchema as fileExpression } from './generated/files/effect_typecheck';
import {
  effect_typecheck_UserSchema as PrefixedUserSchema,
  effect_typecheck_ExpressionSchema as prefixedExpression,
} from './generated/prefixed';
import {
  alternatingKeys,
  contentField,
  invalidConstraints,
  payloadField,
  protoKey,
  selectedRows,
  sequence,
  wireConstraints,
  wrongLevels,
  wrongRows,
} from '../wire-cases';
import { describe, expect, expectTypeOf, it } from 'bun:test';

// The fixture uses short Rust field names in both flattened records and recursive references. Keep the actual keys in the inputs sent to the decoder.
const fieldA = 'a';
const fieldB = 'b';
const oldValue = 'old_value';
const defaultMapField = 'default_map';
const firstKey = '1';

type TreeNode = Schema.Schema.Type<typeof NodeSchema>;

function sum(node: TreeNode): number {
  return node.children.reduce((total, child) => total + sum(child), node.value);
}

function branch<Leaf extends string | number>(leaf: Leaf) {
  return {
    kind: 'Branch',
    payload: [{ child: { kind: 'Leaf', payload: leaf } }],
  } as const;
}

it('applies map key validators in defaults and at alternating depths', () => {
  const defaults = keyedDefaultSchema();
  const rows = Schema.decodeUnknownResult(defaults);
  expect(rows(selectedRows)).toEqual(Result.succeed(selectedRows));
  expect(Result.isFailure(rows(wrongRows))).toBe(true);
  const schema = alternatingSchema();
  type Root = Schema.Schema.Type<typeof schema>;
  type Child = Root['children'][number];
  expectTypeOf<Root['next']>().toEqualTypeOf<number>();
  expectTypeOf<Child['next']>().toEqualTypeOf<boolean>();
  expectTypeOf<Child['children'][number]>().toEqualTypeOf<Root>();
  const levels = Schema.decodeUnknownResult(schema);
  const record = levels(alternatingKeys);
  expect(record).toEqual(Result.succeed(alternatingKeys));
  if (Result.isSuccess(record)) {
    expect(Schema.encodeResult(schema)(record.success)).toEqual(Result.succeed(alternatingKeys));
  }
  for (const input of wrongLevels) {
    expect(Result.isFailure(levels(input))).toBe(true);
  }
  // Only the child uses the first argument as a value. The parent must still require both services when the caller supplies this codec.
  type WithServices = Schema.Codec<boolean, boolean, 'read', 'write'>;
  type Nested = ReturnType<typeof alternatingSchema<WithServices>>;
  expectTypeOf<Nested['DecodingServices']>().toEqualTypeOf<'read'>();
  expectTypeOf<Nested['EncodingServices']>().toEqualTypeOf<'write'>();
  expectTypeOf<typeof defaults.DecodingServices>().toEqualTypeOf<never>();
});

it('runs each service only where a descendant uses its codec', async () => {
  const { Service: service } = Context;
  const read = service<'read', (label: string) => number>('read');
  const write = service<'write', (label: number) => string>('write');
  const labels = Schema.String.pipe(
    Schema.decodeTo(Schema.Number, {
      decode: SchemaGetter.transformEffect((label: string) => read.pipe(Effect.map((parse) => parse(label)))),
      encode: SchemaGetter.transformEffect((label: number) => write.pipe(Effect.map((format) => format(label)))),
    }),
  );
  const schema = alternatingSchema(labels, Schema.String, Schema.Boolean, Schema.String);
  type Decoded = Schema.Schema.Type<typeof schema>;
  type Wire = Schema.Codec.Encoded<typeof schema>;
  expectTypeOf<typeof schema.DecodingServices>().toEqualTypeOf<'read'>();
  expectTypeOf<typeof schema.EncodingServices>().toEqualTypeOf<'write'>();
  expectTypeOf<Decoded['children'][number]['next']>().toEqualTypeOf<number>();
  expectTypeOf<Wire['children'][number]['next']>().toEqualTypeOf<string>();
  expectTypeOf<Wire['children'][number]['children'][number]>().toEqualTypeOf<Wire>();
  // A key-only factory also passes the value schema to its children. Forwarding it alone must not require either service.
  const unused = bucketsSchema(labels, Schema.String);
  expectTypeOf<typeof unused.DecodingServices>().toEqualTypeOf<never>();
  expectTypeOf<typeof unused.EncodingServices>().toEqualTypeOf<never>();
  const buckets = { entries: { root: 'first' }, children: [{ entries: { leaf: 'last' }, children: [] }] };
  expect(Schema.decodeResult(unused)(buckets)).toEqual(Result.succeed(buckets));
  expect(Schema.encodeResult(unused)(buckets)).toEqual(Result.succeed(buckets));
  const withKeys = bucketsSchema(Schema.Number, labels);
  expectTypeOf<typeof withKeys.DecodingServices>().toEqualTypeOf<'read'>();
  expectTypeOf<typeof withKeys.EncodingServices>().toEqualTypeOf<'write'>();
  expectTypeOf<Schema.Schema.Type<typeof withKeys>['children'][number]['entries'][number]>().toEqualTypeOf<string>();
  const numeric = { entries: {}, children: [{ entries: { [firstKey]: 'one' }, children: [] }] };
  const parseKeys = Schema.decodeEffect(withKeys)(numeric).pipe(Effect.provideService(read, Number), Effect.result);
  expect(await Effect.runPromise(parseKeys)).toEqual(Result.succeed(numeric));
  const leaf = { entries: {}, next: true, children: [] };
  function tree<Label extends number | string>(label: Label) {
    return {
      entries: {},
      next: false,
      children: [{ entries: {}, next: label, children: [leaf] }],
    };
  }
  const reads: string[] = [];
  const writes: number[] = [];
  const decode = Schema.decodeEffect(schema)(tree('2')).pipe(
    Effect.provideService(read, (label) => {
      reads.push(label);
      return Number(label);
    }),
    Effect.result,
  );
  const decoded = await Effect.runPromise(decode);
  expect(decoded).toEqual(Result.succeed(tree(sequence.second)));
  if (Result.isSuccess(decoded)) {
    const encode = Schema.encodeEffect(schema)(decoded.success).pipe(
      Effect.provideService(write, (label) => {
        writes.push(label);
        return String(label);
      }),
      Effect.result,
    );
    expect(await Effect.runPromise(encode)).toEqual(Result.succeed(tree('2')));
  }
  expect(reads).toEqual(['2']);
  expect(writes).toEqual([sequence.second]);
});

describe('specta-effect generated schemas', () => {
  it('checks the same Rust constraints on fields and record keys', () => {
    const decode = Schema.decodeUnknownResult(WireConstraintsSchema);
    expect(decode(wireConstraints)).toEqual(Result.succeed(wireConstraints));
    type Output = Schema.Schema.Type<typeof WireConstraintsSchema>;
    type Wire = Schema.Codec.Encoded<typeof WireConstraintsSchema>;
    expectTypeOf<Wire['keys'][string]>().toEqualTypeOf<string>();
    expectTypeOf<Output['active']>().toEqualTypeOf<true>();
    expectTypeOf<Output['ratio']>().toEqualTypeOf<number>();
    for (const input of invalidConstraints) {
      expect(Result.isFailure(decode(input))).toBe(true);
    }
  });

  it('decodes and encodes a struct with nullable fields', () => {
    const input = { id: 7, name: 'Ada', nickname: null, active: true };
    const decoded = Schema.decodeUnknownResult(UserSchema)(input);
    expect(decoded).toEqual(Result.succeed(input));
    if (Result.isSuccess(decoded)) {
      const user: Schema.Schema.Type<typeof UserSchema> = decoded.success;
      expect(user.id).toBe(input.id);
      expect(Schema.encodeResult(UserSchema)(user)).toEqual(Result.succeed(input));
    }
  });

  it('supports namespace, prefixed, and file layouts', async () => {
    const namespaces = await import('./generated/namespaces');
    const input = { id: 8, name: 'Grace', nickname: null, active: false };
    for (const schema of [namespaces.effect_typecheck.UserSchema, PrefixedUserSchema, FileUserSchema]) {
      expect(Schema.decodeUnknownResult(schema)(input)).toEqual(Result.succeed(input));
    }
  });

  it('decodes exact optional keys', () => {
    const decode = Schema.decodeUnknownResult(OptionalFieldsSchema);
    for (const input of [{ required: 1 }, { required: 1, nickname: null }]) {
      expect(decode(input)).toEqual(Result.succeed(input));
    }
    expect(Result.isFailure(decode({ required: 1, nickname: undefined }))).toBe(true);
  });
});

describe('generic schema factories', () => {
  it('instantiates generic schemas', () => {
    const schema = genericSchema(Schema.Number);
    type GenericNumber = Schema.Schema.Type<typeof schema>;
    const input: GenericNumber = { [payloadField]: 1, values: [sequence.second, sequence.third] };
    expect(Schema.decodeUnknownResult(schema)(input)).toEqual(Result.succeed(input));
    expectTypeOf<GenericNumber['values'][number]>().toEqualTypeOf<number>();
  });

  it('applies chained generic defaults', () => {
    const schema = defaultsSchema();
    type Defaults = Schema.Schema.Type<typeof schema>;
    const input: Defaults = { first: 'one', second: 'two' };
    expect(Schema.decodeUnknownResult(schema)(input)).toEqual(Result.succeed(input));
    expectTypeOf<Defaults['second']>().toEqualTypeOf<string>();
    const chained = defaultsSchema(Schema.NumberFromString);
    expectTypeOf<Schema.Schema.Type<typeof chained>['second']>().toEqualTypeOf<number>();
    expectTypeOf<Schema.Codec.Encoded<typeof chained>['second']>().toEqualTypeOf<string>();
    expect(Schema.decodeResult(chained)({ first: '1', second: '2' })).toEqual(Result.succeed({ first: 1, second: 2 }));
    const later = defaultsSchema(undefined, Schema.Boolean);
    expectTypeOf<Schema.Schema.Type<typeof later>['first']>().toEqualTypeOf<string>();
    expectTypeOf<Schema.Schema.Type<typeof later>['second']>().toEqualTypeOf<boolean>();
    const mixed = { first: 'one', second: false };
    expect(Schema.decodeResult(later)(mixed)).toEqual(Result.succeed(mixed));
  });

  it('decodes generic maps with default and explicit key schemas', () => {
    const defaultMap = { values: { true: 'yes' } };
    expect(Schema.decodeUnknownResult(genericMapSchema())(defaultMap)).toEqual(Result.succeed(defaultMap));
    const integerMap = genericMapSchema(Schema.Int, Schema.Int, Schema.String);
    const numeric = { values: { [firstKey]: 'one' } };
    expect(Schema.decodeUnknownResult(integerMap)(numeric)).toEqual(Result.succeed(numeric));
    const chained = { marker: null, values: { false: 'no' } };
    expect(Schema.decodeUnknownResult(chainedMapSchema())(chained)).toEqual(Result.succeed(chained));
  });

  it('decodes tagged generic enums', () => {
    const decode = Schema.decodeUnknownResult(messageSchema(Schema.String));
    for (const input of [
      { type: 'hello', [contentField]: 'Ada' },
      { type: 'ping' },
      { type: 'goodbye', [contentField]: { reason: null } },
    ] as const) {
      expect(decode(input)).toEqual(Result.succeed(input));
    }
  });

  it('decodes a complex nested value', () => {
    const input = {
      user: { id: 1, name: 'Ada', nickname: null, active: true },
      generic: { [payloadField]: 2, values: [sequence.third] },
      defaulted: { first: 'a', second: 'b' },
      messages: [{ type: 'hello', [contentField]: 'hi' }],
      booleans: { true: [sequence.first, sequence.second] },
      pair: [sequence.first, null],
      optional: { required: 1 },
      chained: { marker: null, values: { false: 'no' } },
      [defaultMapField]: { marker: true, [payloadField]: { values: { true: 'yes' } } },
    } as const;
    expect(Schema.decodeUnknownResult(ComplexSchema)(input)).toEqual(Result.succeed(input));
  });
});

describe('Serde aliases and flattening', () => {
  it('accepts exactly one Serde field alias', () => {
    expect(Schema.is(AliasedSchema)({ [payloadField]: 'new', other: 1 })).toBe(true);
    expect(Schema.is(AliasedSchema)({ [oldValue]: 'old', other: 1 })).toBe(true);
    expect(Schema.is(AliasedSchema)({ [payloadField]: 'new', [oldValue]: 'old', other: 1 })).toBe(false);
    expect(Schema.is(AliasedSchema)({ other: 1 })).toBe(false);
  });

  it('resolves defaults on generic map-key wrappers', () => {
    const input = { values: { true: 'yes' } };
    expect(Schema.decodeUnknownResult(DefaultedKeyMapSchema)(input)).toEqual(Result.succeed(input));
  });

  it('rejects partial optional flattened payloads', () => {
    expect(Schema.is(OptionalFlattenSchema)({ id: 1 })).toBe(true);
    expect(Schema.is(OptionalFlattenSchema)({ id: 1, [fieldA]: 1, [fieldB]: 2 })).toBe(true);
    expect(Schema.is(OptionalFlattenSchema)({ id: 1, [fieldA]: 1 })).toBe(false);
  });

  it('rejects invalid values in optional flattened maps', () => {
    expect(Schema.is(OptionalMapFlattenSchema)({ id: 1 })).toBe(true);
    expect(Schema.is(OptionalMapFlattenSchema)({ id: 1, x: 'value' })).toBe(true);
    expect(Schema.is(OptionalMapFlattenSchema)({ id: 1, x: 1 })).toBe(false);
  });
});

describe('recursive references', () => {
  it('decodes mutually recursive schemas', () => {
    const input = { [fieldB]: { [fieldA]: { [fieldB]: null } } };
    expect(Schema.is(MutualASchema)(input)).toBe(true);
    expect(Schema.decodeUnknownResult(MutualBSchema)(input.b)).toEqual(Result.succeed(input.b));
    type Left = Schema.Schema.Type<typeof MutualASchema>;
    type Right = Schema.Schema.Type<typeof MutualBSchema>;
    expectTypeOf<Left['b']>().toEqualTypeOf<Right | null | undefined>();
    expectTypeOf<Right['a']>().toEqualTypeOf<Left | null | undefined>();
    expectTypeOf<{ [fieldB]: { [fieldA]: string } }>().not.toExtend<Left>();
    expect(Schema.is(MutualASchema)({ [fieldB]: { [fieldA]: 'wrong' } })).toBe(false);
  });

  it('preserves recursion through a generic argument and a default', () => {
    type Wrapped = Schema.Schema.Type<typeof CycleASchema>;
    type Child = NonNullable<Wrapped['b']>[number]['value'];
    expectTypeOf<NonNullable<Child['a']>[number]['value']>().toEqualTypeOf<Wrapped>();
    const wrapped = { [fieldB]: [{ [payloadField]: { [fieldA]: [{ [payloadField]: {} }] } }] };
    expect(Schema.decodeResult(CycleASchema)(wrapped)).toEqual(Result.succeed(wrapped));
    const schema = defaultCycleASchema();
    type Defaulted = Schema.Schema.Type<typeof schema>;
    expectTypeOf<NonNullable<Defaulted['value']>['a']>().toEqualTypeOf<Defaulted>();
    const input = { [payloadField]: { [fieldA]: { [payloadField]: null } } };
    expect(Schema.decodeUnknownResult(schema)(input)).toEqual(Result.succeed(input));
    expect(Schema.encodeResult(schema)(input)).toEqual(Result.succeed(input));
  });

  it('instantiates generic schema factories in generic defaults', () => {
    const schema = genericMapDefaultSchema();
    type Decoded = Schema.Schema.Type<typeof schema>;
    type Encoded = Schema.Codec.Encoded<typeof schema>;
    expectTypeOf<Decoded['value']['values'][string]>().toEqualTypeOf<number>();
    expectTypeOf<Encoded['value']['values'][string]>().toEqualTypeOf<number>();
    const input = { [payloadField]: { values: { [firstKey]: 1 } } };
    expect(Schema.decodeUnknownResult(schema)(input)).toEqual(Result.succeed(input));
    expect(Schema.encodeResult(schema)(input)).toEqual(Result.succeed(input));
  });

  it('decodes recursive schemas', () => {
    expectTypeOf<TreeNode['children'][number]>().toEqualTypeOf<TreeNode>();
    expectTypeOf<(typeof NodeSchema)['~type.make.in']['children'][number]['value']>().toEqualTypeOf<number>();
    expectTypeOf<(typeof NodeSchema.Iso)['children'][number]['value']>().toEqualTypeOf<number>();
    expectTypeOf<{ [payloadField]: number; children: string[] }>().not.toExtend<TreeNode>();
    const input = { [payloadField]: 1, children: [{ [payloadField]: 2, children: [] }] };
    const decoded = Schema.decodeUnknownResult(NodeSchema)(input);
    expect(decoded).toEqual(Result.succeed(input));
    if (Result.isSuccess(decoded)) {
      expect(sum(decoded.success)).toBe(sequence.third);
      expect(Schema.encodeResult(NodeSchema)(decoded.success)).toEqual(Result.succeed(input));
    }
    expect(Result.isFailure(Schema.decodeUnknownResult(NodeSchema)({ ...input, children: ['wrong'] }))).toBe(true);
  });

  it('keeps decoded and encoded labels distinct at every depth', () => {
    type NumericArguments = Parameters<typeof treeSchema<typeof Schema.NumberFromString>>;
    expectTypeOf<[]>().not.toExtend<NumericArguments>();
    expectTypeOf<[undefined]>().not.toExtend<NumericArguments>();
    const schema = treeSchema(Schema.NumberFromString);
    type Decoded = Schema.Schema.Type<typeof schema>;
    type Encoded = Schema.Codec.Encoded<typeof schema>;
    expectTypeOf<Decoded['children'][number]['children'][number]['label']>().toEqualTypeOf<number>();
    expectTypeOf<Encoded['children'][number]['children'][number]['label']>().toEqualTypeOf<string>();
    expectTypeOf<{ label: number; children: Encoded[] }>().not.toExtend<Decoded>();
    expectTypeOf<{ label: string; children: Decoded[] }>().not.toExtend<Encoded>();
    const wire = { label: '1', children: [{ label: '2', children: [{ label: '3', children: [] }] }] };
    const tree = { label: 1, children: [{ label: 2, children: [{ label: sequence.third, children: [] }] }] };
    expect(Schema.decodeResult(schema)(wire)).toEqual(Result.succeed(tree));
    expect(Schema.encodeResult(schema)(tree)).toEqual(Result.succeed(wire));
    expect(Result.isFailure(Schema.decodeUnknownResult(schema)({ ...wire, children: [tree] }))).toBe(true);
    expect(Result.isFailure(Schema.encodeUnknownResult(schema)({ ...tree, children: [wire] }))).toBe(true);
    const defaults = treeSchema();
    expectTypeOf<Schema.Schema.Type<typeof defaults>['children'][number]['label']>().toEqualTypeOf<string>();
    expect(Schema.decodeResult(defaults)(wire)).toEqual(Result.succeed(wire));
  });

  it('round-trips a recursive union across module boundaries in every layout', async () => {
    const namespaces = await import('./generated/namespaces');
    const factories = [expressionSchema, fileExpression, prefixedExpression, namespaces.effect_typecheck.ExpressionSchema] as const;
    for (const factory of factories) {
      const schema = factory(Schema.NumberFromString);
      type Tree = Schema.Schema.Type<typeof schema>;
      type Wire = Schema.Codec.Encoded<typeof schema>;
      type Nested = Extract<Tree, { kind: 'Branch' }>['payload'][number]['child'];
      type Encoded = Extract<Wire, { kind: 'Branch' }>['payload'][number]['child'];
      expectTypeOf<Nested>().toEqualTypeOf<Tree>();
      expectTypeOf<Extract<Nested, { kind: 'Leaf' }>['payload']>().toEqualTypeOf<number>();
      expectTypeOf<Extract<Encoded, { kind: 'Leaf' }>['payload']>().toEqualTypeOf<string>();
      expect(Schema.decodeResult(schema)(branch('2'))).toEqual(Result.succeed(branch(sequence.second)));
      expect(Schema.encodeResult(schema)(branch(sequence.second))).toEqual(Result.succeed(branch('2')));
      expect(Result.isFailure(Schema.decodeUnknownResult(schema)(branch(sequence.second)))).toBe(true);
    }
  });
});

describe('record keys', () => {
  it('preserves __proto__ as an own property', () => {
    const input = { [protoKey]: 'safe' };
    const decoded = Schema.decodeUnknownResult(ProtoFieldSchema)(input);
    expect(decoded).toEqual(Result.succeed(input));
    if (Result.isSuccess(decoded)) {
      expect(Object.hasOwn(decoded.success, protoKey)).toBe(true);
      expect(decoded.success[protoKey]).toBe('safe');
    }
  });

  it('decodes flattened maps without validating fixed fields twice', () => {
    const input = { id: 1, extra: 'value' };
    const decoded = Schema.decodeUnknownResult(FlattenedSchema)(input);
    expect(Result.isSuccess(decoded)).toBe(true);
    if (Result.isSuccess(decoded)) {
      expect(JSON.stringify(decoded.success)).toBe(JSON.stringify(input));
    }
  });
});
