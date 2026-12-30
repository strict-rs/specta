// The runtime exporters consume these Rust wire shapes. Keep the serialized names here so each case can vary one field without changing its siblings.
const payloadField = 'value';
const contentField = 'data';
const sequence = { first: 1, second: 2, third: 3, fourth: 4 } as const;
const signedKey = '-2';
const newtypeKey = '42';
const overflowI32 = '2147483648';
const keyFields = {
  integers: 'integer_keys',
  strings: 'string_keys',
  booleans: 'boolean_keys',
  newtypes: 'newtype_keys',
  booleanNewtypes: 'boolean_newtype_keys',
  enumeration: 'enum_keys',
  finite: 'generic_finite_keys',
  nested: 'nested_generic_finite_keys',
  remote: 'remote_keys',
} as const;

const variants = {
  unit: 'Unit',
  newtype: 'Newtype',
  tuple: 'Tuple',
  first: 'First',
  second: 'Second',
  third: 'Third',
  named: 'Variant',
} as const;

const emptyMaps = {
  [keyFields.integers]: {},
  [keyFields.strings]: {},
  [keyFields.booleans]: {},
  [keyFields.newtypes]: {},
  [keyFields.booleanNewtypes]: {},
  [keyFields.enumeration]: {},
  [keyFields.finite]: {},
  [keyFields.nested]: {},
  [keyFields.remote]: {},
};

const finiteEntry = { [variants.first]: 'value' };
const populatedMaps = {
  [keyFields.integers]: { [signedKey]: 'value' },
  [keyFields.strings]: {},
  [keyFields.booleans]: { true: 'value' },
  [keyFields.newtypes]: { [newtypeKey]: 'value' },
  [keyFields.booleanNewtypes]: { false: 'value' },
  [keyFields.enumeration]: finiteEntry,
  [keyFields.finite]: finiteEntry,
  [keyFields.nested]: finiteEntry,
  [keyFields.remote]: { [newtypeKey]: 'value' },
};

const genericMaps = {
  booleans: { values: { true: 'yes' } },
  integers: { values: { [signedKey]: 'value' } },
  finite: { values: finiteEntry },
  chained: { marker: true, values: { false: 'value' } },
};
const invalidMaps = {
  booleans: { values: { invalid: 'no' } },
  integers: { values: { nope: 'no' } },
  finite: { values: { [variants.third]: 'no' } },
  chained: { marker: true, values: { invalid: 'no' } },
};

// The combined case exercises a malformed record. Isolating each bad key also catches a decoder that checks only the first map.
const invalidGenericMaps = [
  invalidMaps,
  { ...genericMaps, booleans: invalidMaps.booleans },
  { ...genericMaps, integers: invalidMaps.integers },
  { ...genericMaps, finite: invalidMaps.finite },
  { ...genericMaps, chained: invalidMaps.chained },
];

const selectedRows = { selected: true, rows: { false: 'kept' } };
const wrongRows = { ...selectedRows, rows: { [signedKey]: 'wrong key' } };
// A valid key at one level is invalid at the next. Check both swaps so reusing the first validator cannot accidentally pass.
const leaf = { entries: { false: 'leaf' }, next: sequence.first, children: [] };
const branch = { entries: { [sequence.second]: 'branch' }, next: true, children: [leaf] };
const alternatingKeys = { entries: { true: 'root' }, next: sequence.second, children: [branch] };
const wrongLevels = [
  { ...alternatingKeys, entries: branch.entries },
  { ...alternatingKeys, children: [{ ...branch, entries: leaf.entries }] },
  { ...alternatingKeys, children: [{ ...branch, children: [{ ...leaf, entries: branch.entries }] }] },
];

const externalConflict = { [variants.newtype]: 'value', [variants.tuple]: [sequence.first, true] };
const contextualCases = [
  [{ kind: 'Value', [variants.unit]: null }, true],
  [{ kind: 'Value', [variants.newtype]: 1 }, true],
  [{ kind: 'Value', [variants.unit]: null, [variants.newtype]: 1 }, false],
] as const;
const mapWrapperCases = [
  [{ kind: 'Value', [variants.first]: { [payloadField]: 1 } }, true],
  [{ kind: 'Value', [variants.second]: { label: 'ok' } }, true],
  [{ kind: 'Value', [variants.first]: { [payloadField]: 1 }, [variants.second]: { label: 'no' } }, false],
] as const;
const untaggedCases = [{ [variants.named]: 'value', extra: true }, { extra: true }];

// A computed property creates an own property. The same name before a colon in an object literal would select the prototype.
const protoKey = '__proto__';
const protoField = { [protoKey]: 'value' };
const supplementary = '\u{1F600}';
const highSurrogate = '\uD800';
const lowSurrogate = '\uDC00';

const maxU64 = '18446744073709551615';
const overflowU64 = '18446744073709551616';
const maxPort = 65_535;
const invalidPort = 65_536;
const zeroPort = 0;
const lowerI8 = -128;
const upperI8 = 127;
const overflowI8 = 128;
const wireConstraints = {
  active: true as const,
  port: maxPort,
  keys: { [maxPort]: 'last' },
  ratio: 1,
  counter: maxU64,
  symbol: supplementary,
  labels: ['red', 'blue'],
  slots: [lowerI8, upperI8],
};

// Change a single field in each input so a validator cannot accept a bad value while rejecting the record for a different reason.
const invalidConstraints = [
  { ...wireConstraints, active: false },
  { ...wireConstraints, port: zeroPort },
  { ...wireConstraints, port: invalidPort },
  { ...wireConstraints, keys: { [zeroPort]: 'zero' } },
  { ...wireConstraints, keys: { [invalidPort]: 'overflow' } },
  { ...wireConstraints, ratio: null },
  { ...wireConstraints, ratio: sequence.second },
  { ...wireConstraints, counter: overflowU64 },
  { ...wireConstraints, counter: '01' },
  { ...wireConstraints, counter: 'not a number' },
  { ...wireConstraints, symbol: highSurrogate },
  { ...wireConstraints, symbol: 'ab' },
  { ...wireConstraints, labels: ['red', 'red'] },
  { ...wireConstraints, slots: [] },
  { ...wireConstraints, slots: [lowerI8, lowerI8] },
  { ...wireConstraints, slots: [lowerI8, sequence.first, upperI8] },
  { ...wireConstraints, slots: [overflowI8] },
];

export {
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
};
