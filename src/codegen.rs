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
                ast::TopDefinition::Struct(s) => self.generate_struct(s),
                _ => quote! {},
            })
            .fold(quote!(), |acc, def| quote! {$acc $def})
    }

    fn generate_struct(&self, struct_def: &ast::StructDefinition) -> c::Tokens {
        let name = struct_def.name.clone();
        let fields_tokens = struct_def
            .fields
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

    fn generate_function(&self, func: &ast::FunctionDefinition) -> c::Tokens {
        unimplemented!()
    }

    fn generate_statement(&self, stmt: &ast::Statement) -> c::Tokens {
        unimplemented!()
    }

    fn generate_expression(&self, expr: &ast::Expression) -> c::Tokens {
        unimplemented!()
    }

    fn generate_type(&self, ty: &types::Type) -> c::Tokens {
        match ty {
            types::Type::Trivial(types::TrivialType { name }) => quote! {$name},
            _ => quote! {},
        }
    }
}
