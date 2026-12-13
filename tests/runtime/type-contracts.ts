import type { AliasGroups_Deserialize, AliasGroups_Serialize, ClosedOuter, RecursiveRecord, StrictRecord, IntegerDomains } from '../../.runtime-fixtures/schemas';

type Assignable<From, To> = [From] extends [To] ? true : false;
type IsAny<T> = 0 extends (1 & T) ? true : false;

export const checkedTypes: {
  mixedAliasesAccepted: Assignable<{ given: string; last: string }, AliasGroups_Deserialize>;
  duplicateAliasesAccepted: Assignable<{ given: string; first: string; last: string }, AliasGroups_Deserialize>;
  optionalAliasAccepted: Assignable<{ given: string; last: string; ageYears: number }, AliasGroups_Deserialize>;
  duplicateOptionalAliasesAccepted: Assignable<{ first: string; last: string; age: number; ageYears: number }, AliasGroups_Deserialize>;
  aliasOnlyOutputAccepted: Assignable<{ given: string; lastName: string; age: number }, AliasGroups_Serialize>;
  missingFlattenedFieldAccepted: Assignable<{ id: number }, ClosedOuter>;
  recursiveIsAny: IsAny<RecursiveRecord>;
  nestedValueIsAny: IsAny<RecursiveRecord['children'][number]['value']>;
  wrongNestedValueAccepted: Assignable<{ value: number; children: { value: string; children: [] }[] }, RecursiveRecord>;
  missingRequiredValueAccepted: Assignable<{ maybe: null }, StrictRecord>;
  wrongIntegerTypeAccepted: Assignable<string, IntegerDomains['unsigned32']>;
  validRecursiveValueAccepted: Assignable<{ value: number; children: { value: number; children: [] }[] }, RecursiveRecord>;
} = {
  mixedAliasesAccepted: true,
  duplicateAliasesAccepted: false,
  optionalAliasAccepted: true,
  duplicateOptionalAliasesAccepted: false,
  aliasOnlyOutputAccepted: false,
  missingFlattenedFieldAccepted: false,
  recursiveIsAny: false,
  nestedValueIsAny: false,
  wrongNestedValueAccepted: false,
  missingRequiredValueAccepted: false,
  wrongIntegerTypeAccepted: false,
  validRecursiveValueAccepted: true,
};
