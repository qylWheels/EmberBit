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
    /// Map of function type to typedef name in C.
    func_typedef_map: HashMap<types::FunctionType, String>,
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

        // Initialize the func_typedef_map.
        let func_typedef_map = semantic_checker
            .get_used_func_types()
            .iter()
            .enumerate()
            .map(|(i, func_type)| (func_type.clone(), format!("_funcptr_{}", i)))
            .collect::<HashMap<_, _>>();

        Self {
            semantic_checker,
            uint_map,
            sint_map,
            func_typedef_map,
        }
    }

    fn generate_struct_name(&self, module_name: &str, struct_name: &str) -> String {
        format!("_{}_{}", module_name, struct_name)
    }

    fn generate_struct_name_token(&self, module_name: &str, struct_name: &str) -> c::Tokens {
        quote! { $(self.generate_struct_name(module_name, struct_name)) }
    }

    fn generate_struct_method_name(
        &self,
        module_name: &str,
        struct_name: &str,
        method_name: &str,
    ) -> String {
        format!("_{}_{}_{}", module_name, struct_name, method_name)
    }

    /// Generate the name of a struct method/static method in C.
    fn generate_struct_method_name_token(
        &self,
        module_name: &str,
        struct_name: &str,
        method_name: &str,
    ) -> c::Tokens {
        quote! { $(self.generate_struct_method_name(module_name, struct_name, method_name)) }
    }

    pub fn generate_module(&self, module_name: &str, module: &ast::Module) -> c::Tokens {
        // Generate typedefs for used function types.
        let funcptr_typedef_tokens = self
            .func_typedef_map
            .iter()
            .map(|(func_type, typedef_name)| {
                let return_type_tokens = self.generate_type(&func_type.return_type);
                let param_type_tokens = func_type
                    .params
                    .iter()
                    .map(|ty| {
                        let ty_tokens = self.generate_type(ty);
                        quote! {
                            $ty_tokens
                        }
                    })
                    .collect::<Vec<_>>();
                quote! {
                    typedef $return_type_tokens(*$typedef_name)($(for param_ty in param_type_tokens join(, ) => $param_ty));$['\r']
                }
            })
            .collect::<Vec<_>>();

        // Generate forward declarations for top definitions.
        let topdef_forward_decl_tokens = module
            .top_definitions
            .iter()
            .map(|topdef| match topdef {
                ast::TopDefinition::Struct(s) => {
                    let static_method_forward_decl_tokens = s.static_methods.iter().map(|static_method| {
                        let static_method_name = static_method.name.clone();
                        let static_method_name_in_c = self.generate_struct_method_name(module_name, &s.name, &static_method_name);
                        let new_ast = ast::FunctionDefinition {
                            name: static_method_name_in_c,
                            params: static_method.params.clone(),
                            return_type: static_method.return_type.clone(),
                            body: static_method.body.clone(),
                        };
                        let func_decl_tokens = self.generate_function_decl(
                            &new_ast,
                            &self.semantic_checker.get_type_of_function(
                                &new_ast
                            ).unwrap()
                        );
                        quote! { $func_decl_tokens;$['\r'] }
                    }).collect::<Vec<_>>();
                    let method_forward_decl_tokens = s.methods.iter().map(|method| {
                        let method_name = method.name.clone();
                        let method_name_in_c = self.generate_struct_method_name(module_name, &s.name, &method_name);
                        let new_ast = ast::FunctionDefinition {
                            name: method_name_in_c,
                            params: method.params.clone(),
                            return_type: method.return_type.clone(),
                            body: method.body.clone(),
                        };
                        let func_decl_tokens = self.generate_function_decl(
                            &new_ast,
                            &self.semantic_checker.get_type_of_function(
                                &new_ast
                            ).unwrap()
                        );
                        quote! { $func_decl_tokens;$['\r'] }
                    }).collect::<Vec<_>>();
                    let interface_method_forward_decl_tokens = s.interfaces.iter().map(|interface| {
                        interface.1.iter().map(|interface_method| {
                            let interface_method_name_in_c = self.generate_struct_method_name(module_name, &s.name, &interface_method.name);
                            let new_ast = ast::FunctionDefinition {
                                name: interface_method_name_in_c,
                                params: interface_method.params.clone(),
                                return_type: interface_method.return_type.clone(),
                                body: interface_method.body.clone(),
                            };
                            let func_decl_tokens = self.generate_function_decl(
                                &new_ast,
                                &self.semantic_checker.get_type_of_function(
                                    &new_ast
                                ).unwrap()
                            );
                            quote! { $func_decl_tokens;$['\r'] }
                        }).collect::<Vec<_>>()
                    }).collect::<Vec<_>>();
                    quote! {
                        $(for static_method in static_method_forward_decl_tokens join(;$['\n']) => $static_method)
                        $(for method in method_forward_decl_tokens join(;$['\n']) => $method)
                        $(for interface_method in interface_method_forward_decl_tokens.iter().flatten() join(;$['\n']) => $interface_method)
                        struct $(s.name.clone());$['\r']
                    }
                }
                ast::TopDefinition::Function(f) => {
                    let func_decl_tokens = self.generate_function_decl(f, &self.semantic_checker.get_type_of_function(f).unwrap());
                    quote! { $func_decl_tokens;$['\r'] }
                }
                ast::TopDefinition::FunctionTemplate(_) => {
                    unreachable!("Function templates must have been desugared")
                }
                _ => quote! {},
            })
            .collect::<Vec<_>>();

        let module_tokens = module
            .top_definitions
            .iter()
            .map(|topdef| match topdef {
                ast::TopDefinition::Struct(s) => self.generate_struct(module_name, s),
                ast::TopDefinition::Function(f) => self.generate_function(module_name, f),
                _ => quote! {},
            })
            .fold(quote!(), |acc, def| quote! {$acc $def});

        quote! {
            $("/* Function pointer typedefs. */")
            $(funcptr_typedef_tokens)
            $['\n']

            $("/* Top definitions forward declarations. */")
            $(topdef_forward_decl_tokens)
            $['\n']

            $("/* Top definitions implementations. */")
            $(module_tokens)
        }
    }

    fn generate_struct(&self, module_name: &str, struct_def: &ast::StructDefinition) -> c::Tokens {
        let name = struct_def.name.clone();
        let fields_tokens = struct_def
            .fields
            .iter()
            .map(|(id, ty)| {
                let ty_tokens = self.generate_type(ty);
                quote! {
                    $ty_tokens $id;
                }
            })
            .collect::<Vec<_>>();
        let static_method_tokens = struct_def
            .static_methods
            .iter()
            .map(|static_method| {
                let static_method_name = static_method.name.clone();
                let new_ast = ast::FunctionDefinition {
                    name: self.generate_struct_method_name(module_name, &name, &static_method_name),
                    params: static_method.params.clone(),
                    return_type: static_method.return_type.clone(),
                    body: static_method.body.clone(),
                };
                self.generate_function(module_name, &new_ast)
            })
            .collect::<Vec<_>>();
        let method_tokens = struct_def
            .methods
            .iter()
            .map(|method| {
                let method_name = method.name.clone();
                let new_ast = ast::FunctionDefinition {
                    name: self.generate_struct_method_name(module_name, &name, &method_name),
                    params: method.params.clone(),
                    return_type: method.return_type.clone(),
                    body: method.body.clone(),
                };
                self.generate_function(module_name, &new_ast)
            })
            .collect::<Vec<_>>();
        let interface_method_tokens = struct_def
            .interfaces
            .iter()
            .map(|interface| {
                interface
                    .1
                    .iter()
                    .map(|interface_method| {
                        let interface_method_name_in_c = self.generate_struct_method_name(
                            module_name,
                            &name,
                            &interface_method.name,
                        );
                        let new_ast = ast::FunctionDefinition {
                            name: interface_method_name_in_c,
                            params: interface_method.params.clone(),
                            return_type: interface_method.return_type.clone(),
                            body: interface_method.body.clone(),
                        };
                        self.generate_function(module_name, &new_ast)
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        quote! {
            struct $name {
                $(for field in fields_tokens join($['\r']) => $field)
            };$['\n']
            $(for static_method in static_method_tokens join($['\n']) => $static_method)
            $(for method in method_tokens join($['\n']) => $method)
            $(for interface_method in interface_method_tokens.iter().flatten() join(;$['\n']) => $interface_method)
        }
    }

    fn generate_function(&self, module_name: &str, func: &ast::FunctionDefinition) -> c::Tokens {
        let func_type = types::FunctionType {
            params: func.params.iter().map(|(_, ty)| ty.clone()).collect(),
            return_type: Box::new(func.return_type.clone()),
        };
        let stmt_tokens = func
            .body
            .iter()
            .map(|stmt| quote! { $(self.generate_statement(module_name, stmt))$['\r'] })
            .collect::<Vec<_>>();
        let func_decl_tokens = self.generate_function_decl(func, &func_type);
        quote! {
            $func_decl_tokens {
                $(stmt_tokens)
            }$['\n']
        }
    }

    fn generate_statement(&self, module_name: &str, stmt: &ast::Statement) -> c::Tokens {
        match stmt {
            ast::Statement::ConstDef(ast::ConstDefStatement { name, ty: _, expr })
            | ast::Statement::VarDef(ast::VarDefStatement { name, ty: _, expr }) => {
                let ty = self.semantic_checker.get_type_of_expression(expr).unwrap();
                let expr_tokens = self.generate_expression(module_name, expr);
                let qualifier = if matches!(stmt, ast::Statement::ConstDef(_)) {
                    "const"
                } else {
                    ""
                };
                let decl_tokens = self.generate_variable_decl(name, ty);
                quote! {
                    $qualifier $decl_tokens = $expr_tokens;
                }
            }
            ast::Statement::Assignment(ast::AssignmentStatement { lhs, rhs }) => {
                let lhs_tokens = self.generate_expression(module_name, lhs);
                let rhs_tokens = self.generate_expression(module_name, rhs);
                quote! {
                    $lhs_tokens = $rhs_tokens;
                }
            }
            ast::Statement::If(ast::IfStatement {
                condition,
                then_branch,
                else_branch,
            }) => {
                let cond_tokens = self.generate_expression(module_name, condition);
                let then_branch_tokens = then_branch
                    .iter()
                    .map(|stmt| self.generate_statement(module_name, stmt))
                    .collect::<Vec<_>>();
                let else_branch_tokens = else_branch
                    .iter()
                    .map(|stmt| self.generate_statement(module_name, stmt))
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
                let cond_tokens = self.generate_expression(module_name, condition);
                let body_tokens = body
                    .iter()
                    .map(|stmt| self.generate_statement(module_name, stmt))
                    .collect::<Vec<_>>();
                quote! {
                    while ($cond_tokens) {
                        $(body_tokens)
                    }
                }
            }
            ast::Statement::Return(ast::ReturnStatement { expr }) => {
                let expr_tokens = self.generate_expression(module_name, expr);
                quote! {
                    return $expr_tokens;
                }
            }
            ast::Statement::Expression(ast::ExpressionStatement { expr }) => {
                let expr_tokens = self.generate_expression(module_name, expr);
                quote! {
                    $expr_tokens;
                }
            }
        }
    }

    fn generate_expression(&self, module_name: &str, expr: &ast::Expression) -> c::Tokens {
        match expr {
            ast::Expression::Binary(ast::BinaryExpression { lhs, op, rhs }) => {
                let lhs_tokens = self.generate_expression(module_name, lhs);
                let rhs_tokens = self.generate_expression(module_name, rhs);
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
                let callee_tokens = self.generate_expression(module_name, callee);
                let args_tokens = args
                    .iter()
                    .map(|arg| self.generate_expression(module_name, arg))
                    .collect::<Vec<_>>();
                match self
                    .semantic_checker
                    .get_type_of_expression(callee)
                    .unwrap()
                {
                    types::Type::Method(_) => {
                        let obj_tokens = match &**callee {
                            ast::Expression::FieldAccess(ast::FieldAccessExpression {
                                base,
                                field: _,
                            }) => quote! { &$(self.generate_expression(module_name, base)) },
                            ast::Expression::PointerFieldAccess(
                                ast::PointerFieldAccessExpression { base, field: _ },
                            ) => self.generate_expression(module_name, base),
                            _ => unreachable!(),
                        };
                        let comma_token = if args_tokens.is_empty() { "" } else { ", " };
                        quote! {
                            $callee_tokens($obj_tokens$comma_token$(for arg in args_tokens join(, ) => $arg))
                        }
                    }
                    types::Type::FunctionTemplate(_) => {
                        unreachable!("Function templates must have been desugared")
                    }
                    _ => {
                        quote! {
                            $callee_tokens($(for arg in args_tokens join(, ) => $arg))
                        }
                    }
                }
            }
            ast::Expression::Struct(ast::StructExpression { name, fields }) => {
                let fields_tokens = fields
                    .iter()
                    .map(|(_, expr)| {
                        let expr_tokens = self.generate_expression(module_name, expr);
                        quote! {
                            $expr_tokens
                        }
                    })
                    .collect::<Vec<_>>();
                quote! {
                    (struct $name){$(for field in fields_tokens join(, ) => $field)}
                }
            }
            ast::Expression::FieldAccess(ast::FieldAccessExpression { base, field }) => {
                let base_tokens = self.generate_expression(module_name, base);
                let expr_type = self.semantic_checker.get_type_of_expression(expr).unwrap();
                match expr_type {
                    types::Type::Method(_) => {
                        let struct_name = match self
                            .semantic_checker
                            .get_type_of_expression(&**base)
                            .unwrap()
                        {
                            types::Type::Trivial(s) => s.name.clone(),
                            _ => unreachable!(),
                        };
                        quote! {
                            $(self.generate_struct_method_name_token(module_name, &struct_name, &field.name))
                        }
                    }
                    _ => {
                        quote! {
                            $base_tokens.$(&field.name)
                        }
                    }
                }
            }
            ast::Expression::PointerFieldAccess(ast::PointerFieldAccessExpression {
                base,
                field,
            }) => {
                let base_tokens = self.generate_expression(module_name, base);
                let expr_type = self.semantic_checker.get_type_of_expression(expr).unwrap();
                match expr_type {
                    types::Type::Method(_) => {
                        let struct_name = match self
                            .semantic_checker
                            .get_type_of_expression(&**base)
                            .unwrap()
                        {
                            types::Type::ImmutablePointer(ty) | types::Type::MutablePointer(ty) => {
                                match &**ty {
                                    types::Type::Trivial(s) => s.name.clone(),
                                    _ => unreachable!(),
                                }
                            }
                            _ => unreachable!(),
                        };
                        quote! {
                            $(self.generate_struct_method_name_token(module_name, &struct_name, &field.name))
                        }
                    }
                    _ => {
                        quote! {
                            $base_tokens->$(&field.name)
                        }
                    }
                }
            }
            ast::Expression::StaticMethodAccess(ast::StaticMethodAccessExpression {
                struct_name,
                method_name,
            }) => {
                quote! {
                    $(self.generate_struct_method_name_token(module_name, &struct_name.name, &method_name.name))
                }
            }
            ast::Expression::AddressOfMutable(expr) | ast::Expression::AddressOfImmutable(expr) => {
                let expr_tokens = self.generate_expression(module_name, expr);
                quote! { &$expr_tokens }
            }
            ast::Expression::Identifier(ast::Identifier { name }) => quote! { $name },
            ast::Expression::Integer(ast::IntegerLiteral { value }) => quote! { $(*value) },
            ast::Expression::Bool(ast::BoolLiteral { value }) => {
                let value = if *value { 1 } else { 0 };
                quote! { $value }
            }
            other => unimplemented!("Expression type not implemented: {:?}", other),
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
                // Other types (We only support new type name for structs).
                _ => quote! { struct $name },
            },
            types::Type::ImmutablePointer(ty) => {
                let ty_tokens = self.generate_type(ty);
                quote! { const $ty_tokens * }
            }
            types::Type::MutablePointer(ty) => {
                let ty_tokens = self.generate_type(ty);
                quote! { $ty_tokens * }
            }
            types::Type::Function(func_ty) => {
                let return_type_tokens = self.generate_type(&func_ty.return_type);
                let param_type_tokens = func_ty.params.iter().map(|ty| self.generate_type(ty));
                quote! {
                    $(return_type_tokens) (*)($(for param in param_type_tokens join(, ) => $param))
                }
            }
            _ => unimplemented!(),
        }
    }

    /// Generate variable declaration.
    /// Example: `int a`, `int *a`, `int (*a)()`.
    fn generate_variable_decl(&self, id: &str, ty: &types::Type, is_const: bool) -> c::Tokens {
        let qualifier = if is_const { "const" } else { "" };
        match ty {
            types::Type::Function(func_ty) => {
                let return_type_tokens = self.generate_type(&func_ty.return_type);
                let param_type_tokens = func_ty.params.iter().map(|ty| self.generate_type(ty));
                quote! {
                    $(return_type_tokens) (*$qualifier $id)($(for param in param_type_tokens join(, ) => $param))
                }
            }
            other => {
                quote! {
                    $qualifier $(self.generate_type(other)) $id
                }
            }
        }
    }

    /// Generate function declaration.
    /// Example: `int a(int b, int c)`. (Not includes semicolon)
    fn generate_function_decl(
        &self,
        func: &ast::FunctionDefinition,
        func_type: &types::FunctionType,
    ) -> c::Tokens {
        let param_tokens = func
            .params
            .iter()
            .map(|(id, ty)| quote! { $(self.generate_variable_decl(id, ty)) });
        match &*func_type.return_type {
            types::Type::Function(ty) => {
                let funcptr_return_type_tokens = self.generate_type(&ty.return_type);
                let funcptr_param_type_tokens = ty.params.iter().map(|ty| self.generate_type(ty));
                quote! {
                    $(funcptr_return_type_tokens) (*$(&func.name)($(for param in param_tokens join(, ) => $param)))($(for funcptr_param in funcptr_param_type_tokens join(, ) => $funcptr_param))
                }
            }
            other => {
                let return_type_tokens = self.generate_type(other);
                quote! {
                    $(return_type_tokens) $(&func.name)($(for param in param_tokens join(, ) => $param))
                }
            }
        }
    }
}
