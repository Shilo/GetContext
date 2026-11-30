import { structuredPatch, diffWordsWithSpace } from 'diff';
console.log(structuredPatch('a','b','x\n','y\n'), diffWordsWithSpace('a b','a c'));