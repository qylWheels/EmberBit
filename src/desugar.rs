//! Desugarer is used to desugar the AST.
//!
//! Desugar list:
//! - Function templates -> Function definitions

use std::collections::HashMap;
use std::collections::HashSet;

use crate::ast;
use crate::ast::*;
use crate::types;

#[derive(Debug, Clone)]
pub struct Desugarer {
    /// Type of expression.
    pub type_of_expr: HashMap<ast::Expression, types::Type>,
    /// Log instantiated function template types.
    instantiated_func_template_types: HashMap<String, HashSet<types::FunctionType>>,
    /// (id, instantiated function template definitions).
    instantiated_func_templates: HashMap<String, Vec<FunctionDefinition>>,
}

impl Desugarer {
    pub fn new(
        type_of_expr: HashMap<ast::Expression, types::Type>,
        instantiated_func_template_types: HashMap<String, HashSet<types::FunctionType>>,
    ) -> Self {
        Self {
            type_of_expr,
            instantiated_func_template_types,
            instantiated_func_templates: HashMap::new(),
        }
    }

    fn get_type_of_function(func: &FunctionDefinition) -> types::FunctionType {
        let params = func
            .params
            .iter()
            .map(|(_, ty)| ty.clone())
            .collect::<Vec<_>>();
        let ret = func.return_type.clone();
        types::FunctionType {
            params,
            return_type: Box::new(ret),
        }
    }

    pub fn desugar_module(&mut self, module: &Module) -> Module {
        let mut desugared_module = Module {
            top_definitions: Vec::new(),
        };
        for def in &module.top_definitions {
            let desugared_defs = match def {
                TopDefinition::Import(i) => vec![TopDefinition::Import(self.desugar_import(i))],
                TopDefinition::Struct(s) => vec![TopDefinition::Struct(self.desugar_struct_def(s))],
                TopDefinition::Function(f) => {
                    vec![TopDefinition::Function(self.desugar_function(f))]
                }
                TopDefinition::Interface(i) => {
                    vec![TopDefinition::Interface(self.desugar_interface(i))]
                }
                TopDefinition::FunctionTemplate(ft) => {
                    let desugared_funcs = self.desugar_function_template(ft);
                    self.instantiated_func_templates
                        .insert(ft.def.name.clone(), desugared_funcs.clone());
                    desugared_funcs
                        .iter()
                        .map(|func| TopDefinition::Function(func.clone()))
                        .collect::<Vec<_>>()
                }
            };
            desugared_module.top_definitions.extend(desugared_defs);
        }
        desugared_module
    }

    fn desugar_import(&mut self, import: &ImportDefinition) -> ImportDefinition {
        import.clone()
    }

    fn desugar_function(&mut self, func: &FunctionDefinition) -> FunctionDefinition {
        let desugared_stmts = func
            .body
            .iter()
            .map(|stmt| self.desugar_statement(stmt))
            .collect::<Vec<_>>();

        FunctionDefinition {
            name: func.name.clone(),
            params: func.params.clone(),
            return_type: func.return_type.clone(),
            body: desugared_stmts,
        }
    }

    fn desugar_interface(&mut self, interface: &InterfaceDefinition) -> InterfaceDefinition {
        interface.clone()
    }

    fn desugar_struct_def(&mut self, struct_def: &StructDefinition) -> StructDefinition {
        struct_def.clone()
    }

    fn desugar_function_template(
        &mut self,
        ft: &FunctionTemplateDefinition,
    ) -> Vec<FunctionDefinition> {
        self.instantiated_func_template_types
            .get(&ft.def.name)
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, func_type)| {
                let name = format!("{}_{}", ft.def.name.clone(), i);
                let params = ft
                    .def
                    .params
                    .iter()
                    .map(|(name, _)| name)
                    .zip(&func_type.params)
                    .map(|(name, ty)| (name.clone(), ty.clone()))
                    .collect::<Vec<_>>();
                let return_type = *(func_type.return_type.clone());
                let body = ft.def.body.clone();
                FunctionDefinition {
                    name,
                    params,
                    return_type,
                    body,
                }
            })
            .collect::<Vec<_>>()
    }

    fn desugar_statement(&mut self, stmt: &Statement) -> Statement {
        match stmt {
            Statement::ConstDef(ConstDefStatement { name, ty, expr }) => {
                Statement::ConstDef(ConstDefStatement {
                    name: name.clone(),
                    ty: ty.clone(),
                    expr: self.desugar_expression(expr),
                })
            }
            Statement::VarDef(VarDefStatement { name, ty, expr }) => {
                Statement::VarDef(VarDefStatement {
                    name: name.clone(),
                    ty: ty.clone(),
                    expr: self.desugar_expression(expr),
                })
            }
            Statement::Assignment(AssignmentStatement { lhs, rhs }) => {
                Statement::Assignment(AssignmentStatement {
                    lhs: self.desugar_expression(lhs),
                    rhs: self.desugar_expression(rhs),
                })
            }
            Statement::If(IfStatement {
                condition,
                then_branch,
                else_branch,
            }) => Statement::If(IfStatement {
                condition: Box::new(self.desugar_expression(condition)),
                then_branch: then_branch
                    .iter()
                    .map(|stmt| self.desugar_statement(stmt))
                    .collect(),
                else_branch: else_branch
                    .iter()
                    .map(|stmt| self.desugar_statement(stmt))
                    .collect(),
            }),
            Statement::While(WhileStatement { condition, body }) => {
                Statement::While(WhileStatement {
                    condition: self.desugar_expression(condition),
                    body: body
                        .iter()
                        .map(|stmt| self.desugar_statement(stmt))
                        .collect(),
                })
            }
            Statement::Return(ReturnStatement { expr }) => Statement::Return(ReturnStatement {
                expr: self.desugar_expression(expr),
            }),
            Statement::Expression(ExpressionStatement { expr }) => {
                Statement::Expression(ExpressionStatement {
                    expr: self.desugar_expression(expr),
                })
            }
        }
    }

    fn desugar_expression(&mut self, expr: &Expression) -> Expression {
        match expr {
            Expression::Array(ArrayExpression { elements }) => Expression::Array(ArrayExpression {
                elements: elements
                    .iter()
                    .map(|element| self.desugar_expression(element))
                    .collect(),
            }),
            Expression::Tuple(TupleExpression { elements }) => Expression::Tuple(TupleExpression {
                elements: elements
                    .iter()
                    .map(|element| self.desugar_expression(element))
                    .collect(),
            }),
            Expression::Binary(BinaryExpression { lhs, op, rhs }) => {
                Expression::Binary(BinaryExpression {
                    lhs: Box::new(self.desugar_expression(lhs)),
                    op: op.clone(),
                    rhs: Box::new(self.desugar_expression(rhs)),
                })
            }
            Expression::Slice(SliceExpression { base, start, end }) => {
                Expression::Slice(SliceExpression {
                    base: Box::new(self.desugar_expression(base)),
                    start: Box::new(self.desugar_expression(start)),
                    end: Box::new(self.desugar_expression(end)),
                })
            }
            Expression::Index(IndexExpression { base, index }) => {
                Expression::Index(IndexExpression {
                    base: Box::new(self.desugar_expression(base)),
                    index: Box::new(self.desugar_expression(index)),
                })
            }
            Expression::Call(CallExpression { callee, args }) => {
                let desugared_callee_expr = if let ast::Expression::Identifier(id) = &**callee
                    && self
                        .instantiated_func_template_types
                        .get(&id.name)
                        .is_some()
                {
                    let instantiated_funcs =
                        self.instantiated_func_templates.get(&id.name).unwrap();
                    let matched_instantiated_func = instantiated_funcs
                        .iter()
                        .find(|f| {
                            let f_param_types = &Self::get_type_of_function(f).params;
                            let actual_arg_types = &args
                                .iter()
                                .map(|arg| self.type_of_expr.get(arg).unwrap().clone())
                                .collect::<Vec<_>>();
                            f_param_types == actual_arg_types
                        })
                        .unwrap();
                    let desugared_callee = ast::Expression::Identifier(ast::Identifier {
                        name: matched_instantiated_func.name.clone(),
                    });
                    // Set the type of the desugared callee to type of the instantiated function,
                    // or it is unable to get type of desuguared callee in codegen.
                    self.type_of_expr.insert(
                        desugared_callee.clone(),
                        types::Type::Function(Self::get_type_of_function(
                            matched_instantiated_func,
                        )),
                    );
                    desugared_callee
                } else {
                    self.desugar_expression(callee)
                };
                let desugared_call_expr = Expression::Call(CallExpression {
                    callee: Box::new(desugared_callee_expr),
                    args: args
                        .iter()
                        .map(|arg| self.desugar_expression(arg))
                        .collect::<Vec<_>>(),
                });
                let ty = self.type_of_expr.get(expr).unwrap();
                self.type_of_expr
                    .insert(desugared_call_expr.clone(), ty.clone());
                desugared_call_expr
            }
            Expression::Struct(StructExpression { name, fields }) => {
                Expression::Struct(StructExpression {
                    name: name.clone(),
                    fields: fields
                        .iter()
                        .map(|(field_name, expr)| {
                            (field_name.clone(), self.desugar_expression(expr))
                        })
                        .collect(),
                })
            }
            Expression::FieldAccess(FieldAccessExpression { base, field }) => {
                Expression::FieldAccess(FieldAccessExpression {
                    base: Box::new(self.desugar_expression(base)),
                    field: field.clone(),
                })
            }
            Expression::AddressOfImmutable(expr) => {
                Expression::AddressOfImmutable(Box::new(self.desugar_expression(expr)))
            }
            Expression::AddressOfMutable(expr) => {
                Expression::AddressOfMutable(Box::new(self.desugar_expression(expr)))
            }
            Expression::PointerFieldAccess(PointerFieldAccessExpression { base, field }) => {
                Expression::PointerFieldAccess(PointerFieldAccessExpression {
                    base: Box::new(self.desugar_expression(base)),
                    field: field.clone(),
                })
            }
            Expression::StaticMethodAccess(StaticMethodAccessExpression {
                struct_name,
                method_name,
            }) => Expression::StaticMethodAccess(StaticMethodAccessExpression {
                struct_name: struct_name.clone(),
                method_name: method_name.clone(),
            }),
            Expression::Integer(_) | Expression::Bool(_) | Expression::Identifier(_) => {
                expr.clone()
            }
        }
    }
}
