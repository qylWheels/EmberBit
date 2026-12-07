use crate::ast;
use crate::types;

use winnow::Parser;
use winnow::Result;
use winnow::ascii::*;
use winnow::combinator::*;
use winnow::token::*;

macro_rules! ws {
    ($inner:expr) => {
        delimited(multispace0, $inner, multispace0)
    };
}

macro_rules! lws {
    ($inner:expr) => {
        preceded(multispace0, $inner)
    };
}

pub fn parse_module<'a>(input: &mut &'a str) -> Result<ast::Module> {
    enum TopDefinition {
        Struct(ast::StructDefinition),
        Function(ast::FunctionDefinition),
        Interface(ast::InterfaceDefinition),
        FunctionTemplate(ast::FunctionTemplateDefinition),
    }

    repeat(
        0..,
        ws!(alt((
            parse_function_template.map(TopDefinition::FunctionTemplate),
            parse_function.map(TopDefinition::Function),
            parse_struct_definition.map(TopDefinition::Struct),
            parse_interface_definition.map(TopDefinition::Interface),
        ))),
    )
    .map(|topdefs: Vec<TopDefinition>| {
        let topdefs = topdefs
            .iter()
            .map(|topdef| match topdef {
                TopDefinition::FunctionTemplate(ft) => {
                    ast::TopDefinition::FunctionTemplate(ft.clone())
                }
                TopDefinition::Function(f) => ast::TopDefinition::Function(f.clone()),
                TopDefinition::Struct(s) => ast::TopDefinition::Struct(s.clone()),
                TopDefinition::Interface(i) => ast::TopDefinition::Interface(i.clone()),
            })
            .collect::<Vec<_>>();
        ast::Module {
            top_definitions: topdefs,
        }
    })
    .parse_next(input)
}

fn parse_struct_definition<'a>(input: &mut &'a str) -> Result<ast::StructDefinition> {
    let parse_field_def = parse_id_and_type.map(|(id, ty)| (id.clone(), ty.clone()));

    let parse_static_method_def_block =
        ("static_methods", ws!(parse_function_block)).map(|(_, methods)| methods);

    let parse_method_def_block = ("methods", ws!(parse_function_block)).map(|(_, methods)| methods);

    let parse_interface_impl_block = (
        ws!(parse_available_name),
        ws!("{"),
        ws!(repeat(0.., parse_function)),
        ws!("}"),
    )
        .map(|(name, _, methods, _): (String, _, Vec<_>, _)| (name.clone(), methods.clone()));

    let parse_interface_def_block = (
        "interfaces",
        ws!("{"),
        repeat(0.., parse_interface_impl_block),
        ws! {"}"},
    )
        .map(|(_, _, interfaces, _): (_, _, Vec<_>, _)| {
            interfaces
                .iter()
                .map(|interface| (interface.0.clone(), interface.1.clone()))
                .collect::<Vec<_>>()
        });

    let parse_struct_def = (
        "struct",
        multispace1,
        ws!(parse_available_name),
        '{',
        ws!(repeat(0.., ws!(terminated(ws!(parse_field_def), ';')))),
        ws!(opt(parse_static_method_def_block)),
        ws!(opt(parse_method_def_block)),
        ws!(opt(parse_interface_def_block)),
        '}',
    )
        .map(
            |(_, _, id, _, fields, static_methods_opt, methods_opt, interfaces_opt, _)| {
                ast::StructDefinition {
                    name: id.clone(),
                    fields,
                    static_methods: if let Some(static_methods) = static_methods_opt {
                        static_methods
                    } else {
                        vec![]
                    },
                    methods: if let Some(methods) = methods_opt {
                        methods
                    } else {
                        vec![]
                    },
                    interfaces: if let Some(interfaces) = interfaces_opt {
                        interfaces
                    } else {
                        vec![]
                    },
                }
            },
        );

    alt((parse_struct_def,)).parse_next(input)
}

fn parse_interface_definition<'a>(input: &mut &'a str) -> Result<ast::InterfaceDefinition> {
    let parse_method_signature = (
        ("func", space1),
        ws!(parse_available_name),
        '(',
        ws!(separated(0.., ws!(parse_id_and_type), ',')).map(|args: Vec<(String, types::Type)>| {
            args.iter()
                .map(|(id, ty)| (id.clone(), ty.clone()))
                .collect::<Vec<_>>()
        }),
        ')',
        ws!(parse_type),
    )
        .map(
            |(_, name, _, params, _, return_type)| ast::FunctionSignature {
                name,
                params,
                return_type,
            },
        );

    let parse_interface_def = (
        "interface",
        multispace1,
        ws!(parse_available_name),
        '{',
        ws!(repeat(
            0..,
            ws!(terminated(ws!(parse_method_signature), ';'))
        )),
        '}',
    )
        .map(|(_, _, id, _, method_sigs, _)| ast::InterfaceDefinition {
            name: id,
            method_sigs,
        });

    alt((parse_interface_def,)).parse_next(input)
}

fn parse_function_block<'a>(input: &mut &'a str) -> Result<Vec<ast::FunctionDefinition>> {
    ("{", ws!(repeat(0.., ws!(parse_function))), '}')
        .map(|(_, funcs, _)| funcs)
        .parse_next(input)
}

fn parse_function<'a>(input: &mut &'a str) -> Result<ast::FunctionDefinition> {
    let parse_function_def = (
        ("func", space1),
        ws!(parse_available_name),
        '(',
        ws!(separated(0.., ws!(parse_id_and_type), ',')).map(|args: Vec<(String, types::Type)>| {
            args.iter()
                .map(|(id, ty)| (id.clone(), ty.clone()))
                .collect::<Vec<_>>()
        }),
        ')',
        (space1, ws!(parse_type)),
        '{',
        ws!(repeat(0.., ws!(parse_statement))),
        '}',
    )
        .map(
            |((_, _), id, _, params, _, (_, ret_ty), _, body, _)| ast::FunctionDefinition {
                name: id.clone(),
                params,
                return_type: ret_ty,
                body,
            },
        );

    alt((parse_function_def,)).parse_next(input)
}

fn parse_function_template<'a>(input: &mut &'a str) -> Result<ast::FunctionTemplateDefinition> {
    let parse_function_template_def = (
        ("func", space1),
        ws!(parse_available_name),
        ws!(parse_type_variables),
        '(',
        ws!(separated(0.., ws!(parse_id_and_type), ',')).map(|args: Vec<(String, types::Type)>| {
            args.iter()
                .map(|(id, ty)| (id.clone(), ty.clone()))
                .collect::<Vec<_>>()
        }),
        ')',
        (space1, ws!(parse_type)),
        '{',
        ws!(repeat(0.., ws!(parse_statement))),
        '}',
    )
        .map(
            |((_, _), id, type_variables, _, params, _, (_, ret_ty), _, body, _)| {
                ast::FunctionTemplateDefinition {
                    type_variables,
                    def: ast::FunctionDefinition {
                        name: id.clone(),
                        params,
                        return_type: ret_ty,
                        body,
                    },
                }
            },
        );

    alt((parse_function_template_def,)).parse_next(input)
}

fn parse_statement<'a>(input: &mut &'a str) -> Result<ast::Statement> {
    let parse_const_statement = (
        "const",
        space1,
        ws!(parse_identifier),
        opt((':', ws!(parse_type))),
        '=',
        ws!(parse_expression),
        ';',
    )
        .map(|(_, _, id, char_and_ty_opt, _, expr, _)| {
            let id = match id {
                ast::Expression::Identifier(id) => id.name,
                _ => panic!("Expected identifier in lhs of const statement"),
            };
            ast::Statement::ConstDef(ast::ConstDefStatement {
                name: id,
                ty: char_and_ty_opt.map(|(_, ty)| ty),
                expr,
            })
        });

    let parse_var_statement = (
        "var",
        space1,
        ws!(parse_identifier),
        opt((':', ws!(parse_type))),
        '=',
        ws!(parse_expression),
        ';',
    )
        .map(|(_, _, id, char_and_ty_opt, _, expr, _)| {
            let id = match id {
                ast::Expression::Identifier(id) => id.name,
                _ => panic!("Expected identifier in lhs of var statement"),
            };
            ast::Statement::VarDef(ast::VarDefStatement {
                name: id,
                ty: char_and_ty_opt.map(|(_, ty)| ty),
                expr,
            })
        });

    let parse_assignment_statement = (ws!(parse_expression), '=', ws!(parse_expression), ';')
        .map(|(lhs, _, rhs, _)| ast::Statement::Assignment(ast::AssignmentStatement { lhs, rhs }));

    let parse_if_statement = (
        "if",
        space1,
        ws!(parse_expression),
        '{',
        ws!(repeat(0.., ws!(parse_statement))),
        '}',
        opt((
            ws!("else"),
            "{",
            ws!(repeat(0.., ws!(parse_statement))),
            "}",
        )),
    )
        .map(|(_, _, condition, _, then_branch, _, else_branch_opt)| {
            let else_branch = match else_branch_opt {
                Some((_, _, else_branch, _)) => else_branch,
                None => vec![],
            };
            ast::Statement::If(ast::IfStatement {
                condition: Box::new(condition),
                then_branch,
                else_branch,
            })
        });

    let parse_while_statement = (
        "while",
        space1,
        ws!(parse_expression),
        '{',
        ws!(repeat(0.., ws!(parse_statement))),
        '}',
    )
        .map(|(_, _, condition, _, body, _)| {
            ast::Statement::While(ast::WhileStatement { condition, body })
        });

    let parse_return_statement = ("return", space1, parse_expression, ';')
        .map(|(_, _, expr, _)| ast::Statement::Return(ast::ReturnStatement { expr }));

    let parse_expression_statement = (parse_expression, ';')
        .map(|(expr, _)| ast::Statement::Expression(ast::ExpressionStatement { expr }));

    alt((
        parse_const_statement,
        parse_var_statement,
        parse_assignment_statement,
        parse_if_statement,
        parse_while_statement,
        parse_return_statement,
        parse_expression_statement,
    ))
    .parse_next(input)
}

fn parse_trivial_type<'a>(input: &mut &'a str) -> Result<types::Type> {
    parse_available_name
        .map(|s: String| types::Type::Trivial(types::TrivialType { name: s }))
        .parse_next(input)
}

fn parse_immutable_pointer_type<'a>(input: &mut &'a str) -> Result<types::Type> {
    ("*const", ws!(parse_type))
        .map(|(_, ty)| types::Type::ImmutablePointer(Box::new(ty)))
        .parse_next(input)
}

fn parse_mutable_pointer_type<'a>(input: &mut &'a str) -> Result<types::Type> {
    ("*var", ws!(parse_type))
        .map(|(_, ty)| types::Type::MutablePointer(Box::new(ty)))
        .parse_next(input)
}

fn parse_function_type<'a>(input: &mut &'a str) -> Result<types::Type> {
    (
        '(',
        ws!(separated(0.., ws!(parse_type), ',')),
        ')',
        ws!(parse_type),
    )
        .map(
            |(_, param_types, _, return_type): (_, Vec<types::Type>, _, types::Type)| {
                types::Type::Function(types::FunctionType {
                    params: param_types,
                    return_type: Box::new(return_type),
                })
            },
        )
        .parse_next(input)
}

fn parse_type<'a>(input: &mut &'a str) -> Result<types::Type> {
    alt((
        parse_function_type,
        parse_immutable_pointer_type,
        parse_mutable_pointer_type,
        parse_trivial_type,
    ))
    .parse_next(input)
}

fn parse_type_variables<'a>(input: &mut &'a str) -> Result<Vec<types::TypeVariable>> {
    (
        "<",
        ws!(separated(0.., ws!(parse_available_name), ',')),
        ">",
    )
        .map(|(_, type_vars, _): (_, Vec<String>, _)| {
            type_vars
                .into_iter()
                .map(|id| types::TypeVariable { name: id })
                .collect()
        })
        .parse_next(input)
}

fn parse_type_constraints<'a>(input: &mut &'a str) -> Result<Vec<types::Type>> {
    ("<", ws!(separated(0.., ws!(parse_type), ',')), ">")
        .map(|(_, type_constrains, _): (_, Vec<types::Type>, _)| {
            type_constrains.into_iter().collect()
        })
        .parse_next(input)
}

fn parse_expression<'a>(input: &mut &'a str) -> Result<ast::Expression> {
    let prefix_parser = alt((
        "&const".map(|_| {
            Prefix(30, |_, expr: ast::Expression| {
                Ok(ast::Expression::AddressOfImmutable(Box::new(expr)))
            })
        }),
        "&var".map(|_| {
            Prefix(30, |_, expr: ast::Expression| {
                Ok(ast::Expression::AddressOfMutable(Box::new(expr)))
            })
        }),
        fail,
    ));
    let infix_parser = alt((
        alt((
            "<=".map(|_: &str| {
                Infix::Left(20, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Le,
                    }))
                })
            }),
            ">=".map(|_: &str| {
                Infix::Left(20, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Ge,
                    }))
                })
            }),
        )),
        alt((
            "==".map(|_| {
                Infix::Left(18, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Eq,
                    }))
                })
            }),
            "!=".map(|_| {
                Infix::Left(18, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Ne,
                    }))
                })
            }),
        )),
        alt((
            "+".map(|_| {
                Infix::Left(24, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Add,
                    }))
                })
            }),
            "-".map(|_| {
                Infix::Left(24, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Sub,
                    }))
                })
            }),
            "*".map(|_| {
                Infix::Left(28, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Mul,
                    }))
                })
            }),
            "/".map(|_| {
                Infix::Left(28, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Div,
                    }))
                })
            }),
        )),
        alt((
            "<".map(|_: &str| {
                Infix::Left(20, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Lt,
                    }))
                })
            }),
            ">".map(|_: &str| {
                Infix::Left(20, |_, lhs: ast::Expression, rhs: ast::Expression| {
                    Ok(ast::Expression::Binary(ast::BinaryExpression {
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                        op: ast::BinaryOp::Gt,
                    }))
                })
            }),
        )),
        fail,
    ));
    let postfix_parser = alt((
        "::".map(|_| {
            Postfix(30, |input: &mut &str, base: ast::Expression| {
                let struct_name = match base {
                    ast::Expression::Identifier(id) => id.clone(),
                    _ => panic!("Base in static method access expression must be identifier"),
                };

                parse_identifier
                    .map(|expr| {
                        let id = match expr {
                            ast::Expression::Identifier(id) => id.clone(),
                            _ => panic!(
                                "Method name in static method access expression must be identifier",
                            ),
                        };
                        ast::Expression::StaticMethodAccess(ast::StaticMethodAccessExpression {
                            struct_name: struct_name.clone(),
                            method_name: id.clone(),
                        })
                    })
                    .parse_next(input)
            })
        }),
        "->".map(|_| {
            Postfix(30, |input: &mut &str, base: ast::Expression| {
                parse_identifier
                    .map(|expr| {
                        let id = match expr {
                            ast::Expression::Identifier(id) => id.clone(),
                            _ => panic!("Expect identifier, but got {:?}", expr),
                        };
                        ast::Expression::PointerFieldAccess(ast::PointerFieldAccessExpression {
                            base: Box::new(base.clone()),
                            field: id,
                        })
                    })
                    .parse_next(input)
            })
        }),
        ".".map(|_| {
            Postfix(30, |input: &mut &str, base: ast::Expression| {
                parse_identifier
                    .map(|expr| {
                        let id = match expr {
                            ast::Expression::Identifier(id) => id.clone(),
                            _ => panic!("Expect identifier, but got {:?}", expr),
                        };
                        ast::Expression::FieldAccess(ast::FieldAccessExpression {
                            base: Box::new(base.clone()),
                            field: id,
                        })
                    })
                    .parse_next(input)
            })
        }),
        "[".map(|_| {
            Postfix(32, |content: &mut &str, base: ast::Expression| {
                let parse_index = parse_expression.map(|e: ast::Expression| {
                    ast::Expression::Index(ast::IndexExpression {
                        base: Box::new(base.clone()),
                        index: Box::new(e),
                    })
                });
                let parse_range = (parse_expression, ':', parse_expression).map(
                    |(start, _, end): (ast::Expression, _, ast::Expression)| {
                        ast::Expression::Slice(ast::SliceExpression {
                            base: Box::new(base.clone()),
                            start: Box::new(start.clone()),
                            end: Box::new(end.clone()),
                        })
                    },
                );
                (alt((parse_range, parse_index)), ']')
                    .map(|(e, _)| e)
                    .parse_next(content)
            })
        }),
        "(".map(|_| {
            Postfix(31, |input: &mut &str, base: ast::Expression| {
                (separated(0.., parse_expression, ','), ')')
                    .map(|(args, _)| {
                        ast::Expression::Call(ast::CallExpression {
                            callee: Box::new(base.clone()),
                            args,
                        })
                    })
                    .parse_next(input)
            })
        }),
        fail,
    ));

    expression(ws!(alt((parse_struct_expr, parse_atom_expression))))
        .prefix(ws!(prefix_parser))
        .infix(ws!(infix_parser))
        .postfix(ws!(postfix_parser))
        .parse_next(input)
}

fn parse_struct_expr<'a>(input: &mut &'a str) -> Result<ast::Expression> {
    (
        ws!(parse_available_name),
        '{',
        ws!(separated(0.., ws!(parse_id_and_expr), ',')),
        ws!(opt(',')),
        '}',
    )
        .map(|(name, _, fields, _, _)| {
            ast::Expression::Struct(ast::StructExpression { name, fields })
        })
        .parse_next(input)
}

fn parse_atom_expression<'a>(input: &mut &'a str) -> Result<ast::Expression> {
    alt((
        parse_bool,
        parse_identifier,
        parse_integer,
        parse_paren_expr,
    ))
    .parse_next(input)
}

fn parse_paren_expr<'a>(input: &mut &'a str) -> Result<ast::Expression> {
    delimited('(', ws!(parse_expression), ')').parse_next(input)
}

fn parse_identifier<'a>(input: &mut &'a str) -> Result<ast::Expression> {
    parse_available_name
        .map(|s| ast::Expression::Identifier(ast::Identifier { name: s }))
        .parse_next(input)
}

fn parse_integer<'a>(input: &mut &'a str) -> Result<ast::Expression> {
    (opt('-'), one_of('0'..='9'), digit0)
        .map(
            |(sign, first_digit, rest_digits): (Option<char>, char, _)| {
                let prefix = if matches!(sign, Some(_)) {
                    "-".to_string()
                } else {
                    "".to_string()
                };
                format!("{}{}{}", prefix, first_digit, rest_digits)
                    .parse::<i64>()
                    .unwrap()
            },
        )
        .map(|i| ast::Expression::Integer(ast::IntegerLiteral { value: i }))
        .parse_next(input)
}

fn parse_bool<'a>(input: &mut &'a str) -> Result<ast::Expression> {
    alt(("true", "false"))
        .map(|s| ast::Expression::Bool(ast::BoolLiteral { value: s == "true" }))
        .parse_next(input)
}

// TODO: Use this instead of implementing it manually.
fn parse_id_and_type<'a>(input: &mut &'a str) -> Result<(String, types::Type)> {
    (ws!(parse_available_name), ':', ws!(parse_type))
        .map(|(name, _, ty)| (name, ty))
        .parse_next(input)
}

fn parse_id_and_func_type<'a>(input: &mut &'a str) -> Result<(String, types::FunctionType)> {
    (ws!(parse_available_name), ':', ws!(parse_function_type))
        .map(|(name, _, func_type)| {
            let func_type = match func_type {
                types::Type::Function(func_type) => func_type,
                _ => unreachable!(),
            };
            (name, func_type)
        })
        .parse_next(input)
}

fn parse_id_and_expr<'a>(input: &mut &'a str) -> Result<(String, ast::Expression)> {
    (ws!(parse_available_name), ':', ws!(parse_expression))
        .map(|(name, _, expr)| (name, expr))
        .parse_next(input)
}

fn parse_available_name<'a>(input: &mut &'a str) -> Result<String> {
    (
        one_of(('a'..='z', 'A'..='Z', '_')),
        repeat(0.., one_of(('a'..='z', 'A'..='Z', '0'..='9', '_'))),
    )
        .map(|(first, rest): (char, Vec<char>)| {
            format!("{}{}", first, rest.iter().collect::<String>())
        })
        .parse_next(input)
}

fn parse_visibility<'a>(input: &mut &'a str) -> Result<ast::Visibility> {
    alt(("public", "private"))
        .map(|s| match s {
            "public" => ast::Visibility::Public,
            "private" => ast::Visibility::Private,
            _ => panic!("Expect \"public\" or \"private\", but got {:?}", s),
        })
        .parse_next(input)
}

fn parse_mutability<'a>(input: &mut &'a str) -> Result<types::Mutability> {
    alt(("const", "var"))
        .map(|s| match s {
            "const" => types::Mutability::Const,
            "var" => types::Mutability::Var,
            _ => panic!("Expect \"const\" or \"var\", but got {:?}", s),
        })
        .parse_next(input)
}
