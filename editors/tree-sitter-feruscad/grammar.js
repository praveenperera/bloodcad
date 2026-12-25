/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

const PREC = {
  return: 1,
  or: 2,
  and: 3,
  compare: 4,
  add: 5,
  mul: 6,
  unary: 7,
  postfix: 8,
  call: 9,
};

module.exports = grammar({
  name: 'feruscad',

  extras: $ => [
    /\s/,
    $.doc_comment,
    $.line_comment,
    $.block_comment,
  ],

  word: $ => $.identifier,

  rules: {
    source_file: $ => repeat(seq(
      $._item,
      repeat(';'),
    )),

    // Top-level items

    _item: $ => choice(
      $.input_declaration,
      $.let_declaration,
      $.function_declaration,
      $.struct_declaration,
      $.enum_declaration,
    ),

    input_declaration: $ => seq(
      'input',
      field('name', choice($.identifier, $.type_identifier)),
      ':',
      field('type', $._type),
      '=',
      field('default', $._expression),
      optional($.input_range),
    ),

    input_range: $ => seq(
      'in',
      field('start', $._expression),
      '..=',
      field('end', $._expression),
    ),

    let_declaration: $ => seq(
      'let',
      field('target', $._binding_target),
      optional(seq(':', field('type', $._type))),
      '=',
      field('value', $._expression),
    ),

    _binding_target: $ => choice(
      $.identifier,
      $.type_identifier,
      $.tuple_target,
    ),

    tuple_target: $ => seq(
      '(',
      optional(commaSep1(choice($.identifier, $.type_identifier))),
      ')',
    ),

    function_declaration: $ => seq(
      'fn',
      field('name', choice($.identifier, $.type_identifier)),
      field('parameters', $.parameter_list),
      optional(seq('->', field('return_type', $._type))),
      field('body', $.block),
    ),

    parameter_list: $ => seq(
      '(',
      optional(commaSep1($.parameter)),
      ')',
    ),

    parameter: $ => seq(
      field('name', choice($.identifier, $.type_identifier)),
      ':',
      field('type', $._type),
    ),

    struct_declaration: $ => seq(
      'struct',
      field('name', $.type_identifier),
      field('fields', $.field_declaration_list),
    ),

    field_declaration_list: $ => choice(
      seq(
        '{',
        repeat(seq($.field_declaration, optional(choice(',', ';')))),
        '}',
      ),
      seq(
        '(',
        repeat(seq($.field_declaration, optional(choice(',', ';')))),
        ')',
      ),
    ),

    field_declaration: $ => seq(
      field('name', $.identifier),
      ':',
      field('type', $._type),
    ),

    enum_declaration: $ => seq(
      'enum',
      field('name', $.type_identifier),
      field('variants', $.enum_variant_list),
    ),

    enum_variant_list: $ => seq(
      '{',
      repeat(seq($.enum_variant, optional(','))),
      '}',
    ),

    enum_variant: $ => seq(
      field('name', choice($.enum_variant_name, $.type_identifier)),
      optional(choice(
        $.enum_variant_tuple_fields,
        $.enum_variant_brace_fields,
      )),
    ),

    enum_variant_tuple_fields: $ => seq(
      token.immediate('('),
      choice(
        // Single unnamed payload type, e.g. `By(Length)`
        $._type,
        repeat(seq($.field_declaration, optional(choice(',', ';')))),
      ),
      ')',
    ),

    enum_variant_brace_fields: $ => seq(
      '{',
      repeat(seq($.field_declaration, optional(choice(',', ';')))),
      '}',
    ),

    // Types

    _type: $ => choice(
      $.binary_type,
      $.power_type,
      $.generic_type,
      $.tuple_type,
      $.type_identifier,
      $.identifier,
    ),

    binary_type: $ => prec.left(1, seq(
      field('left', $._type),
      field('operator', choice('*', '/')),
      field('right', $._type),
    )),

    power_type: $ => prec(2, seq(
      field('base', $._type),
      '^',
      field('exponent', seq(optional('-'), $.integer_literal)),
    )),

    generic_type: $ => prec(3, seq(
      field('name', $.type_identifier),
      '<',
      optional(commaSep1($._type)),
      '>',
    )),

    tuple_type: $ => seq(
      '(',
      optional(commaSep1($._type)),
      ')',
    ),

    // Blocks and statements

    block: $ => seq(
      '{',
      repeat(seq($._statement, repeat(';'))),
      '}',
    ),

    _statement: $ => choice(
      $.let_declaration,
      $._expression,
    ),

    // Expressions

    _expression: $ => choice(
      $.quantity_literal,
      $.float_literal,
      $.integer_literal,
      $.boolean_literal,
      $.string_literal,
      $.identifier,
      $.type_identifier,
      $.enum_variant_expression,
      $.qualified_case_expression,
      $.call_expression,
      $.record_expression,
      $.method_call_expression,
      $.field_expression,
      $.index_expression,
      $.try_expression,
      $.unary_expression,
      $.binary_expression,
      $.parenthesized_expression,
      $.tuple_expression,
      $.list_expression,
      $.block,
      $.if_expression,
      $.match_expression,
      $.for_expression,
      $.return_expression,
    ),

    // Expressions allowed before `{` in `if`, `match`, and `for` headers
    // (excludes brace-constructed records and brace-argument enum variants so `{` opens the block)
    _non_brace_expression: $ => choice(
      $.quantity_literal,
      $.float_literal,
      $.integer_literal,
      $.boolean_literal,
      $.string_literal,
      $.identifier,
      $.type_identifier,
      alias($._non_brace_enum_variant_expression, $.enum_variant_expression),
      alias($._non_brace_qualified_case_expression, $.qualified_case_expression),
      $.call_expression,
      alias($._non_brace_method_call_expression, $.method_call_expression),
      alias($._non_brace_field_expression, $.field_expression),
      alias($._non_brace_index_expression, $.index_expression),
      alias($._non_brace_try_expression, $.try_expression),
      alias($._non_brace_unary_expression, $.unary_expression),
      alias($._non_brace_binary_expression, $.binary_expression),
      $.parenthesized_expression,
      $.tuple_expression,
      $.list_expression,
      $.block,
      $.if_expression,
      $.match_expression,
      $.for_expression,
    ),

    enum_variant_expression: $ => prec.right(PREC.call, seq(
      field('variant', $.enum_variant_name),
      optional(choice(
        field('arguments', $.argument_list),
        field('arguments', $.brace_argument_list),
      )),
    )),

    _non_brace_enum_variant_expression: $ => prec.right(PREC.call, seq(
      field('variant', $.enum_variant_name),
      optional(field('arguments', $.argument_list)),
    )),

    qualified_case_expression: $ => prec.right(PREC.call, seq(
      field('type', $.type_identifier),
      choice(
        field('variant', alias($._immediate_enum_variant_name, $.enum_variant_name)),
        seq(token.immediate('::'), field('variant', $.type_identifier)),
      ),
      optional(choice(
        field('arguments', $.argument_list),
        field('arguments', $.brace_argument_list),
      )),
    )),

    _non_brace_qualified_case_expression: $ => prec.right(PREC.call, seq(
      field('type', $.type_identifier),
      choice(
        field('variant', alias($._immediate_enum_variant_name, $.enum_variant_name)),
        seq(token.immediate('::'), field('variant', $.type_identifier)),
      ),
      optional(field('arguments', $.argument_list)),
    )),

    call_expression: $ => prec(PREC.call, seq(
      field('function', choice($.identifier, $.type_identifier)),
      field('arguments', $.argument_list),
    )),

    record_expression: $ => prec(PREC.call, seq(
      field('type', $.type_identifier),
      field('arguments', $.brace_argument_list),
    )),

    argument_list: $ => seq(
      token.immediate('('),
      optional(commaSep1($._argument)),
      ')',
    ),

    brace_argument_list: $ => seq(
      '{',
      $.named_argument,
      repeat(seq(',', $.named_argument)),
      optional(','),
      '}',
    ),

    _argument: $ => choice(
      $.named_argument,
      $._expression,
    ),

    named_argument: $ => seq(
      field('name', $._argument_name),
      ':',
      field('value', $._expression),
    ),

    _argument_name: $ => choice(
      $.identifier,
      $.type_identifier,
      'let',
      'fn',
      'struct',
      'enum',
      'input',
      'match',
      'if',
      'else',
      'for',
      'in',
      'with',
      'true',
      'false',
      'return',
    ),

    method_call_expression: $ => prec(PREC.postfix, seq(
      field('receiver', $._expression),
      '.',
      field('method', $.identifier),
      field('arguments', $.argument_list),
    )),

    _non_brace_method_call_expression: $ => prec(PREC.postfix, seq(
      field('receiver', $._non_brace_expression),
      '.',
      field('method', $.identifier),
      field('arguments', $.argument_list),
    )),

    field_expression: $ => prec(PREC.postfix, seq(
      field('object', $._expression),
      '.',
      field('field', $.identifier),
    )),

    _non_brace_field_expression: $ => prec(PREC.postfix, seq(
      field('object', $._non_brace_expression),
      '.',
      field('field', $.identifier),
    )),

    index_expression: $ => prec(PREC.postfix, seq(
      field('target', $._expression),
      token.immediate('['),
      field('index', $._expression),
      ']',
    )),

    _non_brace_index_expression: $ => prec(PREC.postfix, seq(
      field('target', $._non_brace_expression),
      token.immediate('['),
      field('index', $._expression),
      ']',
    )),

    try_expression: $ => prec(PREC.postfix, seq(
      field('value', $._expression),
      '?',
    )),

    _non_brace_try_expression: $ => prec(PREC.postfix, seq(
      field('value', $._non_brace_expression),
      '?',
    )),

    unary_expression: $ => prec(PREC.unary, seq(
      field('operator', choice('-', '!')),
      field('operand', $._expression),
    )),

    _non_brace_unary_expression: $ => prec(PREC.unary, seq(
      field('operator', choice('-', '!')),
      field('operand', $._non_brace_expression),
    )),

    binary_expression: $ => choice(
      prec.left(PREC.or, seq(field('left', $._expression), field('operator', '||'), field('right', $._expression))),
      prec.left(PREC.and, seq(field('left', $._expression), field('operator', '&&'), field('right', $._expression))),
      prec.left(PREC.compare, seq(
        field('left', $._expression),
        field('operator', choice('==', '!=', '<', '<=', '>', '>=')),
        field('right', $._expression),
      )),
      prec.left(PREC.add, seq(
        field('left', $._expression),
        field('operator', choice('+', '-')),
        field('right', $._expression),
      )),
      prec.left(PREC.mul, seq(
        field('left', $._expression),
        field('operator', choice('*', '/', '%')),
        field('right', $._expression),
      )),
    ),

    _non_brace_binary_expression: $ => choice(
      prec.left(PREC.or, seq(field('left', $._non_brace_expression), field('operator', '||'), field('right', $._non_brace_expression))),
      prec.left(PREC.and, seq(field('left', $._non_brace_expression), field('operator', '&&'), field('right', $._non_brace_expression))),
      prec.left(PREC.compare, seq(
        field('left', $._non_brace_expression),
        field('operator', choice('==', '!=', '<', '<=', '>', '>=')),
        field('right', $._non_brace_expression),
      )),
      prec.left(PREC.add, seq(
        field('left', $._non_brace_expression),
        field('operator', choice('+', '-')),
        field('right', $._non_brace_expression),
      )),
      prec.left(PREC.mul, seq(
        field('left', $._non_brace_expression),
        field('operator', choice('*', '/', '%')),
        field('right', $._non_brace_expression),
      )),
    ),

    parenthesized_expression: $ => seq(
      '(',
      $._expression,
      ')',
    ),

    tuple_expression: $ => choice(
      seq('(', ')'),
      seq(
        '(',
        $._expression,
        ',',
        optional(commaSep1($._expression)),
        ')',
      ),
    ),

    list_expression: $ => seq(
      '[',
      optional(commaSep1($._expression)),
      ']',
    ),

    if_expression: $ => seq(
      'if',
      field('condition', $._non_brace_expression),
      field('consequence', $.block),
      optional(seq(
        'else',
        field('alternative', choice($.if_expression, $.block)),
      )),
    ),

    match_expression: $ => seq(
      'match',
      field('value', $._non_brace_expression),
      field('body', $.match_block),
    ),

    match_block: $ => seq(
      '{',
      repeat(seq($.match_arm, optional(choice(',', ';')))),
      '}',
    ),

    match_arm: $ => seq(
      field('pattern', $._pattern),
      '=>',
      field('value', $._expression),
    ),

    for_expression: $ => seq(
      'for',
      field('target', $._binding_target),
      'in',
      field('source', $.for_source),
      repeat(choice($.for_guard, $.for_state)),
      field('body', $.block),
    ),

    for_source: $ => seq(
      $._non_brace_expression,
      optional(seq(
        field('range_operator', choice('..', '..=')),
        $._non_brace_expression,
      )),
    ),

    for_guard: $ => seq(
      'if',
      field('condition', $._non_brace_expression),
    ),

    for_state: $ => seq(
      'with',
      field('name', choice($.identifier, $.type_identifier)),
      '=',
      field('value', $._non_brace_expression),
    ),

    return_expression: $ => prec.right(PREC.return, seq(
      'return',
      optional(field('value', $._expression)),
    )),

    // Patterns

    _pattern: $ => choice(
      $.or_pattern,
      $.case_pattern,
      $.boolean_literal,
      $.negative_integer_pattern,
      $.integer_literal,
      $.string_literal,
      $.identifier,
    ),

    or_pattern: $ => prec.left(seq(
      $._pattern,
      '|',
      $._pattern,
    )),

    case_pattern: $ => seq(
      choice(
        field('variant', $.enum_variant_name),
        seq(
          field('type', $.type_identifier),
          choice(
            field('variant', alias($._immediate_enum_variant_name, $.enum_variant_name)),
            seq(token.immediate('::'), field('variant', $.type_identifier)),
          ),
        ),
        field('variant', $.type_identifier),
      ),
      optional(choice(
        $.case_pattern_tuple_fields,
        $.case_pattern_brace_fields,
      )),
    ),

    case_pattern_tuple_fields: $ => seq(
      token.immediate('('),
      optional(commaSep1($._pattern_field)),
      ')',
    ),

    case_pattern_brace_fields: $ => seq(
      '{',
      optional(commaSep1($._pattern_field)),
      '}',
    ),

    _pattern_field: $ => choice(
      $.rest_pattern,
      $.named_pattern_field,
      $._pattern,
    ),

    named_pattern_field: $ => seq(
      field('name', $.identifier),
      ':',
      field('pattern', $._pattern),
    ),

    rest_pattern: _ => '..',

    negative_integer_pattern: $ => seq(
      '-',
      $.integer_literal,
    ),

    // Literals and tokens

    quantity_literal: $ => seq(
      field('value', choice($.float_literal, $.integer_literal)),
      field('unit', $.unit_suffix),
    ),

    unit_suffix: _ => token.immediate(choice(
      'g/cm3',
      'kg/m3',
      'turn',
      'mm2',
      'mm3',
      'cm2',
      'cm3',
      'deg',
      'rad',
      'min',
      'MPa',
      'kPa',
      'GPa',
      'Nmm',
      'mm',
      'um',
      'µm',
      'μm',
      'cm',
      'in',
      'ft',
      'm2',
      'ml',
      'kg',
      'ms',
      'kN',
      'Nm',
      'm',
      'l',
      'g',
      't',
      's',
      'h',
      'K',
      'N',
    )),

    float_literal: _ => token(choice(
      /[0-9](_?[0-9])*\.[0-9](_?[0-9])*([eE][+-]?[0-9](_?[0-9])*)?/,
      /[0-9](_?[0-9])*[eE][+-]?[0-9](_?[0-9])*/,
    )),

    integer_literal: _ => token(/[0-9](_?[0-9])*/),

    boolean_literal: _ => choice('true', 'false'),

    string_literal: $ => seq(
      '"',
      repeat(choice(
        $.escape_sequence,
        $.string_interpolation,
        $.string_content,
      )),
      token.immediate('"'),
    ),

    escape_sequence: _ => token.immediate(choice(
      /\\[nt\\"'{}]/,
      '{{',
      '}}',
    )),

    string_content: _ => token.immediate(prec(1, /[^"\\{}\n]+/)),

    string_interpolation: $ => seq(
      token.immediate('{'),
      $._expression,
      '}',
    ),

    enum_variant_name: _ => token(seq('.', /[\p{Lu}\p{Lt}][\p{L}\p{N}_]*/u)),

    _immediate_enum_variant_name: _ => token.immediate(seq('.', /[\p{Lu}\p{Lt}][\p{L}\p{N}_]*/u)),

    identifier: _ => /[_\p{Ll}\p{Lo}][\p{L}\p{N}_]*/u,

    type_identifier: _ => /[\p{Lu}\p{Lt}][\p{L}\p{N}_]*/u,

    doc_comment: _ => token(choice(
      /\/\/!.*/,
      /\/\/\/([^/\n].*)?/,
    )),

    line_comment: _ => token(choice(
      /\/\/\/\/.*/,
      /\/\/([^/!\n].*)?/,
    )),

    block_comment: _ => token(seq(
      '/*',
      /[^*]*\*+([^/*][^*]*\*+)*/,
      '/',
    )),
  },
});

function commaSep1(rule) {
  return seq(rule, repeat(seq(',', rule)), optional(','));
}
