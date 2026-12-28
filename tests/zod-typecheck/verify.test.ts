import { expect, expectTypeOf, test } from "bun:test";
import { z } from "zod";
import {
  ContextualExternalWrapperSchema,
  ExternalEnumSchema,
  GenericSchema,
  GenericMapHolderSchema,
  MapOnlyExternalWrapperSchema,
  OptionalFlattenSchema,
  ProtoFieldSchema,
  RecursiveSchema,
  UntaggedMatchingFieldSchema,
  WireTypesSchema,
} from "./generated/bindings";
import {
  ADJACENT_SCHEMA,
  CLOSED_DETAILS_SCHEMA,
  CLOSED_RECORD_SCHEMA,
  CONTACT_DESERIALIZE_SCHEMA,
  CONTACT_SERIALIZE_SCHEMA,
  type Contact_Deserialize,
  EVENT_DESERIALIZE_SCHEMA,
  EVENT_SERIALIZE_SCHEMA,
  EXTERNAL_SCHEMA,
  OPEN_RECORD_SCHEMA,
  RECURSIVE_SCHEMA,
  UNTAGGED_SCHEMA,
  genericSchema,
} from "./generated/records";

test("schema names follow declarations through factories and recursive references", () => {
  const pair = { first: "one", second: "two" };
  expect(genericSchema().safeParse(pair)).toEqual({ success: true, data: pair });
  const tree = { children: [{ children: [] }] };
  expect(RECURSIVE_SCHEMA.safeParse(tree)).toEqual({ success: true, data: tree });
  expect(RECURSIVE_SCHEMA.safeParse({ children: [{}] }).success).toBe(false);
});

test("a closed record accepts independent aliases only on input", () => {
  const canonical = { name: "A", id: 1, age: 9 };
  expect(CONTACT_SERIALIZE_SCHEMA.safeParse(canonical)).toEqual({ success: true, data: canonical });
  expect(CONTACT_SERIALIZE_SCHEMA.safeParse({ display: "A", id: 1, age: 9 }).success).toBe(false);
  expectTypeOf<{ display: string; id: number; years: number }>().toExtend<Contact_Deserialize>();
  expectTypeOf<{ name: string; id: number; age: number; years: number }>().not.toExtend<Contact_Deserialize>();
  for (const name of [{ name: "A" }, { display: "A" }] as const) {
    for (const id of [{ id: 1 }, { identifier: 1 }] as const) {
      const pair = { ...name, ...id };
      for (const input of [pair, { ...pair, age: 9 }, { ...pair, years: 9 }]) {
        expect(CONTACT_DESERIALIZE_SCHEMA.safeParse(input)).toEqual({ success: true, data: input });
      }
    }
  }
  for (const invalid of [
    { ...canonical, display: "A" },
    { ...canonical, years: 9 },
    { ...canonical, extra: true },
    { display: "A", identifier: 1, years: 256 },
    { name: "A" },
  ]) {
    expect(CONTACT_DESERIALIZE_SCHEMA.safeParse(invalid).success).toBe(false);
  }
});

test("the outer record controls unknown keys after flattening", () => {
  const record = { id: 1, value: "present" };
  expect(CLOSED_RECORD_SCHEMA.safeParse(record)).toEqual({ success: true, data: record });
  expect(CLOSED_RECORD_SCHEMA.safeParse({ ...record, extra: true }).success).toBe(false);
  expect(CLOSED_RECORD_SCHEMA.safeParse({ id: 1 }).success).toBe(false);
  expect(OPEN_RECORD_SCHEMA.safeParse({ ...record, extra: true })).toEqual({ success: true, data: record });
  expect(OPEN_RECORD_SCHEMA.safeParse({ ...record, value: 1 }).success).toBe(false);
  expect(CLOSED_DETAILS_SCHEMA.safeParse(record).success).toBe(false);
});

test("tagged payloads share the tag's key space and keep their own boundaries", () => {
  const alias = { kind: "Entry", label: "A" } as const;
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse(alias)).toEqual({ success: true, data: alias });
  expect(EVENT_SERIALIZE_SCHEMA.safeParse(alias).success).toBe(false);
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse({ ...alias, value: "A" }).success).toBe(false);
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse({ ...alias, extra: true }).success).toBe(false);
  const flat = { kind: "Flattened", value: "A" } as const;
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse(flat)).toEqual({ success: true, data: flat });
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse({ ...flat, extra: true }).success).toBe(false);
  expect(EVENT_DESERIALIZE_SCHEMA.safeParse({ kind: "Empty", extra: true }).success).toBe(false);
  const payload = { value: "A" };
  const extra = { ...payload, extra: true };
  const adjacent = { kind: "Entry", payload } as const;
  expect(ADJACENT_SCHEMA.safeParse(adjacent)).toEqual({ success: true, data: adjacent });
  expect(ADJACENT_SCHEMA.safeParse({ ...adjacent, extra: true }).success).toBe(false);
  expect(ADJACENT_SCHEMA.safeParse({ ...adjacent, payload: extra }).success).toBe(false);
  expect(EXTERNAL_SCHEMA.safeParse({ Entry: payload }).success).toBe(true);
  expect(EXTERNAL_SCHEMA.safeParse({ Entry: extra }).success).toBe(false);
  expect(UNTAGGED_SCHEMA.safeParse({ count: 255 }).success).toBe(true);
  expect(UNTAGGED_SCHEMA.safeParse({ count: 255, extra: true }).success).toBe(false);
});

// Explicit schema type arguments must always be backed by runtime schema arguments.
// @ts-expect-error A custom generic cannot silently retain the default string schema.
GenericSchema<z.ZodNumber>();

test("generated schemas validate representative wire values", () => {
  expect(RecursiveSchema.safeParse({ children: [{ children: [] }] }).success).toBe(true);
  expect(GenericSchema().safeParse({ first: "one", second: "two" }).success).toBe(true);
  expect(WireTypesSchema.safeParse({
    character: "😀",
    optional_text: null,
    string_keys: { a: "value" },
    char_keys: { a: "value" },
    integer_keys: { "-2": "value" },
    boolean_keys: { true: "value" },
    newtype_keys: { "42": "value" },
    boolean_newtype_keys: { false: "value" },
    enum_keys: { First: "value" },
    generic_finite_keys: { First: "value" },
    nested_generic_finite_keys: { First: "value" },
    remote_keys: { "42": "value" },
  }).success).toBe(true);
  expect(ExternalEnumSchema.safeParse({ Newtype: "value", Tuple: [1, true] }).success).toBe(false);
  expect(ContextualExternalWrapperSchema.safeParse({ kind: "Value", Unit: null }).success).toBe(true);
  expect(ContextualExternalWrapperSchema.safeParse({ kind: "Value", Newtype: 1 }).success).toBe(true);
  expect(ContextualExternalWrapperSchema.safeParse({ kind: "Value", Unit: null, Newtype: 1 }).success).toBe(false);
  expect(MapOnlyExternalWrapperSchema.safeParse({ kind: "Value", First: { value: 1 } }).success).toBe(true);
  expect(MapOnlyExternalWrapperSchema.safeParse({ kind: "Value", Second: { label: "ok" } }).success).toBe(true);
  expect(MapOnlyExternalWrapperSchema.safeParse({ kind: "Value", First: { value: 1 }, Second: { label: "no" } }).success).toBe(false);
  expect(UntaggedMatchingFieldSchema.safeParse({ Variant: "value", extra: true }).success).toBe(true);
  expect(UntaggedMatchingFieldSchema.safeParse({ extra: true }).success).toBe(true);
  expect(OptionalFlattenSchema.parse({ id: "id", inner: "kept" })).toEqual({ id: "id", inner: "kept" });
  expect(OptionalFlattenSchema.safeParse({ id: "id", inner: 1 }).success).toBe(false);
  expect(OptionalFlattenSchema.safeParse({ id: "id", unrelated: 1 }).success).toBe(true);
  expect(ProtoFieldSchema.safeParse(JSON.parse('{"__proto__":"value"}')).success).toBe(true);
  expect(ProtoFieldSchema.safeParse({}).success).toBe(false);
  expect(GenericMapHolderSchema.safeParse({
    booleans: { values: { true: "yes" } },
    integers: { values: { "-2": "value" } },
    finite: { values: { First: "value" } },
    chained: { marker: true, values: { false: "value" } },
  }).success).toBe(true);
  expect(GenericMapHolderSchema.safeParse({
    booleans: { values: { invalid: "no" } },
    integers: { values: { nope: "no" } },
    finite: { values: { Third: "no" } },
    chained: { marker: true, values: { invalid: "no" } },
  }).success).toBe(false);
});

test("generated schemas reject invalid primitive wire values", () => {
  expect(WireTypesSchema.safeParse({
    character: "too long",
    string_keys: {},
    char_keys: {},
    integer_keys: { invalid: "value" },
    boolean_keys: {},
    newtype_keys: {},
    boolean_newtype_keys: {},
    enum_keys: {},
    generic_finite_keys: {},
    nested_generic_finite_keys: {},
    remote_keys: {},
  }).success).toBe(false);

  expect(WireTypesSchema.safeParse({
    character: "x",
    string_keys: {},
    char_keys: {},
    integer_keys: { "2147483648": "out of range" },
    boolean_keys: {},
    newtype_keys: {},
    boolean_newtype_keys: {},
    enum_keys: {},
    generic_finite_keys: {},
    nested_generic_finite_keys: {},
    remote_keys: {},
  }).success).toBe(false);
});

test("generated string schemas reject lone UTF-16 surrogates", () => {
  // A Rust `String`/`char` is valid UTF-8, so it can never hold a lone
  // surrogate; a JavaScript string can, so the schema must reject one.
  const parse = (overrides: Record<string, unknown>) =>
    WireTypesSchema.safeParse({
      character: "😀",
      optional_text: null,
      string_keys: { a: "value" },
      char_keys: { a: "value" },
      integer_keys: {},
      boolean_keys: {},
      newtype_keys: {},
      boolean_newtype_keys: {},
      enum_keys: {},
      generic_finite_keys: {},
      nested_generic_finite_keys: {},
      remote_keys: {},
      ...overrides,
    }).success;

  expect(parse({ character: "\uD800" })).toBe(false);
  expect(parse({ optional_text: "\uD800" })).toBe(false);
  expect(parse({ string_keys: { a: "\uD800" } })).toBe(false);
  expect(parse({ string_keys: { ["\uD800"]: "value" } })).toBe(false);
  expect(parse({ char_keys: { a: "\uD800" } })).toBe(false);
  expect(parse({ char_keys: { ["\uD800"]: "value" } })).toBe(false);
  expect(parse({ optional_text: undefined })).toBe(true);
});
