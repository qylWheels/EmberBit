use genco::prelude::*;

use crate::{ast, types};

#[derive(Debug, Clone)]
pub struct CodeGenerator;

impl CodeGenerator {
    pub fn new() -> Self {
        Self {}
    }

    pub fn generate_module(&self, module: &ast::Module) -> c::Tokens {
        module
            .top_definitions
            .iter()
            .map(|topdef| match topdef {
                ast::TopDefinition::Struct(ast::StructDefinition {
                    name,
                    fields,
                    methods,
                }) => {
                    let fields_tokens = fields
                        .iter()
                        .map(|(_, id, ty)| {
                            let ty_tokens = self.generate_type(ty);
                            quote! {
                                $ty_tokens $id;
                            }
                        })
                        .fold(quote! {}, |acc, field| quote! {$acc $field});
                    quote! {
                        struct $name {
                            $(fields_tokens)
                        };
                    }
                }
                _ => quote! {},
            })
            .fold(quote!(), |acc, def| quote! {$acc $def})
    }

    fn generate_function(&self, func: &ast::FunctionDefinition) -> c::Tokens {}

    fn generate_statement(&self, stmt: &ast::Statement) -> c::Tokens {}

    fn generate_expression(&self, expr: &ast::Expression) -> c::Tokens {}

    fn generate_type(&self, ty: &types::Type) -> c::Tokens {
        match ty {
            types::Type::Trivial(types::TrivialType { name }) => quote! {$name},
            _ => quote! {},
        }
    }
}
