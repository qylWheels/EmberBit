use std::{collections::HashMap, ffi::*};

use crate::semantic;
use genco::prelude::*;

use crate::{ast, types};

#[derive(Debug, Clone)]
pub struct CodeGenerator<'a> {
    semantic_checker: &'a semantic::SemanticChecker,
    /// Map of integer length to unsigned integer type name in C.
    uint_map: HashMap<usize, String>,
    /// Map of integer length to signed integer type name in C.
    sint_map: HashMap<usize, String>,
}

impl<'a> CodeGenerator<'a> {
    pub fn new(semantic_checker: &'a semantic::SemanticChecker) -> Self {
        // Initialize the uint_map.
        let uint_map_vec = vec![
            (size_of::<c_uchar>(), "unsigned char".to_string()),
            (size_of::<c_ushort>(), "unsigned short".to_string()),
            (size_of::<c_uint>(), "unsigned int".to_string()),
            (size_of::<c_ulong>(), "unsigned long".to_string()),
            (size_of::<c_ulonglong>(), "unsigned long long".to_string()),
        ];
        let uint_map = uint_map_vec.into_iter().collect::<HashMap<usize, String>>();

        // Initialize the sint_map.
        let sint_map_vec = vec![
            (size_of::<c_char>(), "char".to_string()),
            (size_of::<c_short>(), "short".to_string()),
            (size_of::<c_int>(), "int".to_string()),
            (size_of::<c_long>(), "long".to_string()),
            (size_of::<c_longlong>(), "long long".to_string()),
        ];
        let sint_map = sint_map_vec.into_iter().collect::<HashMap<usize, String>>();

        Self {
            semantic_checker,
            uint_map,
            sint_map,
        }
    }

    pub fn generate_module(&self, module: &ast::Module) -> c::Tokens {
        // Generate forward declarations.
        let forward_decls_tokens = module
            .top_definitions
            .iter()
            .map(|topdef| match topdef {
                ast::TopDefinition::Struct(s) => quote! { struct $(s.name.clone());$['\r'] },
                ast::TopDefinition::Function(f) => {
                    let return_type_tokens = self.generate_type(&f.return_type);
                    let name = f.name.clone();
                    let params_tokens = f
                        .params
                        .iter()
                        .map(|(_, id, ty)| {
                            let ty_tokens = self.generate_type(ty);
                            quote! {
                                $ty_tokens $id
                            }
                        })
                        .collect::<Vec<_>>();
                    quote! {$return_type_tokens $name($(for param in params_tokens join(, ) => $param));$['\r']}
                }
                _ => quote! {},
            })
            .collect::<Vec<_>>();

        let module_tokens = module
            .top_definitions
            .iter()
            .map(|topdef| match topdef {
                ast::TopDefinition::Struct(s) => self.generate_struct(s),
                ast::TopDefinition::Function(f) => self.generate_function(f),
                _ => quote! {},
            })
            .fold(quote!(), |acc, def| quote! {$acc $def});

        quote! {
            $(forward_decls_tokens)
            $['\n']
            $(module_tokens)
        }
    }

    fn generate_struct(&self, struct_def: &ast::StructDefinition) -> c::Tokens {
        let name = struct_def.name.clone();

        let method_forward_def_tokens = struct_def
            .methods
            .iter()
            .map(|(_, func)| {
                let return_type_tokens = self.generate_type(&func.return_type);
                let id = func.name.clone();
                let params_tokens = func
                    .params
                    .iter()
                    .map(|(_, id, ty)| {
                        let ty_tokens = self.generate_type(ty);
                        quote! {
                            $ty_tokens $id
                        }
                    })
                    .collect::<Vec<_>>();
                quote! {$return_type_tokens $id($(for param in params_tokens join(, ) => $param));$['\r']}
            })
            .collect::<Vec<_>>();
        let method_def_tokens = struct_def
            .methods
            .iter()
            .map(|(_, func)| self.generate_function(func))
            .collect::<Vec<_>>();
        let method_pointer_typedef_tokens = struct_def
            .methods
            .iter()
            .map(|(_, func)| {
                let return_type_tokens = self.generate_type(&func.return_type);
                let name = func.name.clone();
                let params_tokens = func
                    .params
                    .iter()
                    .map(|(_, id, ty)| {
                        let ty_tokens = self.generate_type(ty);
                        quote! {
                            $ty_tokens $id
                        }
                    })
                    .collect::<Vec<_>>();
                quote! { typedef $return_type_tokens (*$(name)_func)($(for param in params_tokens join(, ) => $param));$['\r']}
            })
            .collect::<Vec<_>>();
        let mut fields_tokens = struct_def
            .fields
            .iter()
            .map(|(_, id, ty)| {
                let ty_tokens = self.generate_type(ty);
                quote! {
                    $ty_tokens $id;
                }
            })
            .collect::<Vec<_>>();
        fields_tokens.extend(
            struct_def
                .methods
                .iter()
                .map(
                    |(_, func)| quote! { $(func.name.clone())_func $(func.name.clone())_func_ptr; },
                )
                .collect::<Vec<_>>()
                .into_iter(),
        );
        quote! {
            $(for forward_def in method_forward_def_tokens join(;$['\r']) => $forward_def)
            $(for def in method_def_tokens join($['\r']) => $def)
            $(for typedef in method_pointer_typedef_tokens join(;$['\r']) => $typedef)
            struct $name {
                $(for field in fields_tokens join($['\r']) => $field)
            };
        }
    }

    fn generate_function(&self, func: &ast::FunctionDefinition) -> c::Tokens {
        let return_type_tokens = self.generate_type(&func.return_type);
        let name = func.name.clone();
        let params_tokens = func
            .params
            .iter()
            .map(|(_, id, ty)| {
                let ty_tokens = self.generate_type(ty);
                quote! {
                    $ty_tokens $id
                }
            })
            .collect::<Vec<_>>();
        let stmt_tokens = func
            .body
            .iter()
            .map(|stmt| quote! { $(self.generate_statement(stmt))$['\r'] })
            .collect::<Vec<_>>();
        quote! {
            $return_type_tokens $name($(for param in params_tokens join(, ) => $param)) {
                $(stmt_tokens)
            }
        }
    }

    fn generate_statement(&self, stmt: &ast::Statement) -> c::Tokens {
        match stmt {
            ast::Statement::ConstDef(ast::ConstDefStatement { name, ty, expr })
            | ast::Statement::VarDef(ast::VarDefStatement { name, ty, expr }) => {
                let ty_tokens = match ty {
                    Some(ty) => self.generate_type(ty),
                    None => self
                        .generate_type(self.semantic_checker.get_type_of_expression(expr).unwrap()),
                };
                let expr_tokens = self.generate_expression(expr);
                let qualifier = if matches!(stmt, ast::Statement::ConstDef(_)) {
                    "const"
                } else {
                    ""
                };
                quote! {
                    $qualifier $ty_tokens $name = $expr_tokens;
                }
            }
            ast::Statement::Assignment(ast::AssignmentStatement { lhs, rhs }) => {
                let lhs_tokens = self.generate_expression(lhs);
                let rhs_tokens = self.generate_expression(rhs);
                quote! {
                    $lhs_tokens = $rhs_tokens;
                }
            }
            ast::Statement::If(ast::IfStatement {
                condition,
                then_branch,
                else_branch,
            }) => {
                let cond_tokens = self.generate_expression(condition);
                let then_branch_tokens = then_branch
                    .iter()
                    .map(|stmt| self.generate_statement(stmt))
                    .collect::<Vec<_>>();
                let else_branch_tokens = else_branch
                    .iter()
                    .map(|stmt| self.generate_statement(stmt))
                    .collect::<Vec<_>>();

                quote! {
                    if ($cond_tokens) {
                        $then_branch_tokens
                    } else {
                        $else_branch_tokens
                    }
                }
            }
            ast::Statement::While(ast::WhileStatement { condition, body }) => {
                let cond_tokens = self.generate_expression(condition);
                let body_tokens = body
                    .iter()
                    .map(|stmt| self.generate_statement(stmt))
                    .collect::<Vec<_>>();
                quote! {
                    while ($cond_tokens) {
                        $(body_tokens)
                    }
                }
            }
            ast::Statement::Return(ast::ReturnStatement { expr }) => {
                let expr_tokens = self.generate_expression(expr);
                quote! {
                    return $expr_tokens;
                }
            }
            ast::Statement::Expression(ast::ExpressionStatement { expr }) => {
                let expr_tokens = self.generate_expression(expr);
                quote! {
                    $expr_tokens;
                }
            }
        }
    }

    fn generate_expression(&self, expr: &ast::Expression) -> c::Tokens {
        match expr {
            ast::Expression::Binary(ast::BinaryExpression { lhs, op, rhs }) => {
                let lhs_tokens = self.generate_expression(lhs);
                let rhs_tokens = self.generate_expression(rhs);
                let op = match op {
                    ast::BinaryOp::Add => "+",
                    ast::BinaryOp::Sub => "-",
                    ast::BinaryOp::Mul => "*",
                    ast::BinaryOp::Div => "/",
                    ast::BinaryOp::Eq => "==",
                    ast::BinaryOp::Ne => "!=",
                    ast::BinaryOp::Lt => "<",
                    ast::BinaryOp::Le => "<=",
                    ast::BinaryOp::Gt => ">",
                    ast::BinaryOp::Ge => ">=",
                };
                quote! {
                    $lhs_tokens $op $rhs_tokens
                }
            }
            ast::Expression::Call(ast::CallExpression { callee, args }) => {
                let callee_tokens = self.generate_expression(callee);
                let args_tokens = args
                    .iter()
                    .map(|arg| self.generate_expression(arg))
                    .collect::<Vec<_>>();
                quote! {
                    $callee_tokens($(for arg in args_tokens join(, ) => $arg))
                }
            }
            ast::Expression::Identifier(ast::Identifier { name }) => quote! { $name },
            ast::Expression::Integer(ast::IntegerLiteral { value }) => quote! { $(*value) },
            ast::Expression::Bool(ast::BoolLiteral { value }) => {
                let value = if *value { 1 } else { 0 };
                quote! { $value }
            }
            _ => quote! {},
        }
    }

    fn generate_type(&self, ty: &types::Type) -> c::Tokens {
        match ty {
            types::Type::Trivial(types::TrivialType { name }) => match name.as_str() {
                // Unsigned integers.
                "u8" => quote! { $(self.uint_map.get(&1).unwrap()) },
                "u16" => quote! { $(self.uint_map.get(&2).unwrap()) },
                "u32" => quote! { $(self.uint_map.get(&4).unwrap()) },
                "u64" => quote! { $(self.uint_map.get(&8).unwrap()) },
                // Signed integers.
                "i8" => quote! { $(self.sint_map.get(&1).unwrap()) },
                "i16" => quote! { $(self.sint_map.get(&2).unwrap()) },
                "i32" => quote! { $(self.sint_map.get(&4).unwrap()) },
                "i64" => quote! { $(self.sint_map.get(&8).unwrap()) },
                // Other types.
                _ => quote! { $name },
            },
            _ => quote! {},
        }
    }
}
