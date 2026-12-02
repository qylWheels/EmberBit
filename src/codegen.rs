use crate::semantic;
use genco::prelude::*;

use crate::{ast, types};

#[derive(Debug, Clone)]
pub struct CodeGenerator<'a> {
    semantic_checker: &'a semantic::SemanticChecker,
}

impl<'a> CodeGenerator<'a> {
    pub fn new(semantic_checker: &'a semantic::SemanticChecker) -> Self {
        Self { semantic_checker }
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
            .map(|stmt| self.generate_statement(stmt))
            .collect::<Vec<_>>();
        quote! {
            $return_type_tokens $name($(for param in params_tokens join(, ) => $param)) {
                $(stmt_tokens)
            }
        }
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
