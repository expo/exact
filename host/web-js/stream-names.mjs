// Whether a module can ask for a stream (LLP 1047.003 D5). A stream starts only where `fetch` reads a function from
// its options' `exactStream` property. A module counts when its executable code names `exactStream` as a runtime
// property, member, export, or bare string/template literal (escaped forms included). Pure data modules (`.json` or
// `export default` of a JSON-literal object or array), comments, embedded prose or code-example strings, declaration
// files, type-only declarations, private class fields, and runtime-built keys do not count; a key read from data or
// built at run time meets `fetch`'s named refusal in development and production alike.
import '../../scripts/installed.mjs';
import { parseSync } from 'rolldown/utils';
import { bare } from '../../js/bake/src/__exact_portable.mjs';

const NAME = 'exactStream';
const WORD = /(?:^|[^A-Za-z0-9_$])exactStream(?![A-Za-z0-9_$])/;
const ESCAPED = /\\(?:[ux0-3eacSm\r\n\u2028\u2029])/;
const TS_CODE = new Set([
  'TSAsExpression', 'TSSatisfiesExpression', 'TSNonNullExpression', 'TSTypeAssertion', 'TSInstantiationExpression',
  'TSParameterProperty', 'TSExportAssignment', 'TSModuleDeclaration', 'TSModuleBlock',
  'TSEnumDeclaration', 'TSEnumBody', 'TSEnumMember',
]);

const isStaticValue = node => {
  if (!node) return false;
  switch (node.type) {
    case 'Literal':
      return typeof node.value !== 'bigint' && !node.regex;
    case 'UnaryExpression':
      return (node.operator === '-' || node.operator === '+') && node.argument?.type === 'Literal' && typeof node.argument.value === 'number';
    case 'ArrayExpression':
      return node.elements.every(e => e && isStaticValue(e));
    case 'ObjectExpression':
      return node.properties.every(p => p.type === 'Property' && !p.computed && !p.method && !p.shorthand && p.kind === 'init'
        && (p.key.type === 'Literal' || p.key.type === 'Identifier') && isStaticValue(p.value));
    default:
      return false;
  }
};

const isStaticDataModule = program => {
  if (program.body.length !== 1 || program.body[0].type !== 'ExportDefaultDeclaration') return false;
  const value = bare(program.body[0].declaration);
  return (value?.type === 'ObjectExpression' || value?.type === 'ArrayExpression') && isStaticValue(value);
};

const bindsName = node => {
  if (!node) return false;
  switch (node.type) {
    case 'Identifier': return node.name === NAME;
    case 'AssignmentPattern': return bindsName(node.left);
    case 'RestElement': return bindsName(node.argument);
    case 'ArrayPattern': return node.elements.some(bindsName);
    case 'ObjectPattern': return node.properties.some(p => bindsName(p.type === 'RestElement' ? p.argument : p.value));
    default: return false;
  }
};

const matches = node => {
  switch (node.type) {
    case 'Literal':
      return node.value === NAME;
    case 'TemplateLiteral':
      return node.expressions.length === 0 && node.quasis[0]?.value.cooked === NAME;
    case 'Property':
    case 'PropertyDefinition':
    case 'AccessorProperty':
    case 'MethodDefinition':
      return !node.computed && node.key?.type === 'Identifier' && node.key.name === NAME;
    case 'MemberExpression':
      return !node.computed && node.property?.type === 'Identifier' && node.property.name === NAME;
    case 'TSParameterProperty': {
      const id = node.parameter.type === 'AssignmentPattern' ? node.parameter.left : node.parameter;
      return id?.type === 'Identifier' && id.name === NAME;
    }
    case 'ExportNamedDeclaration':
      if (node.declaration && !node.declaration.declare) {
        if (node.declaration.type === 'VariableDeclaration' ? node.declaration.declarations.some(d => bindsName(d.id)) : node.declaration.id?.name === NAME) return true;
      }
      return (node.specifiers ?? []).some(s => s.exportKind !== 'type' && s.exported?.type === 'Identifier' && s.exported.name === NAME);
    case 'ExportAllDeclaration':
      return node.exported?.type === 'Identifier' && node.exported.name === NAME;
    default:
      return false;
  }
};

const walk = node => {
  if (!node || typeof node !== 'object') return false;
  if (Array.isArray(node)) return node.some(walk);
  if (node.declare || node.exportKind === 'type' || node.type === 'ImportDeclaration') return false;
  if (node.type === 'MethodDefinition' && node.value?.type === 'TSEmptyBodyFunctionExpression') return false;
  if (node.type === 'JSXAttribute' && node.value?.type === 'Literal') return false;
  if (node.type?.startsWith('TS') && !TS_CODE.has(node.type)) return false;
  if (matches(node)) return true;
  for (const key in node) {
    if (key === 'parent' || (key === 'source' && (node.type === 'ExportNamedDeclaration' || node.type === 'ExportAllDeclaration'))) continue;
    if (walk(node[key])) return true;
  }
  return false;
};

/** Whether the module `id`, whose text is `code`, names `exactStream` in executable code. */
export function namesStream(code, id) {
  const path = id.split(/[?#]/, 1)[0];
  if (/\.d\.[cm]?ts$/i.test(path) || !/\.[cm]?[jt]sx?$/i.test(path)) return false;
  if (!WORD.test(code) && !ESCAPED.test(code)) return false;
  const parsed = parseSync(path, code);
  if (parsed.errors.length) return true;
  if (isStaticDataModule(parsed.program)) return false;
  return walk(parsed.program);
}
