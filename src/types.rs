use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mutability {
    Const,
    Var,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    Trivial(TrivialType),
    ImmutablePointer(Box<Type>),
    MutablePointer(Box<Type>),
    Array(ArrayType),
    Slice(SliceType),
    Tuple(TupleType),
    Function(FunctionType),
    FunctionTemplate(FunctionTemplateType),
    Method(FunctionType),
    StaticMethod(FunctionType),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrivialType {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArrayType {
    pub size: i64,
    pub elem_type: Box<Type>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SliceType {
    pub elem_type: Box<Type>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TupleType {
    pub elem_types: Vec<Type>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionType {
    pub params: Vec<Type>,
    pub return_type: Box<Type>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionTemplateType {
    pub type_variables: Vec<TypeVariable>,
    pub params: Vec<Type>,
    pub return_type: Box<Type>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeVariable {
    pub name: String,
}

pub fn rewrite_type_variables(
    ty_vars: &HashSet<TypeVariable>,
    type_var_to_ty: &HashMap<TypeVariable, Type>,
    ty: &Type,
) -> Type {
    match ty {
        Type::Trivial(TrivialType { name })
            if ty_vars.contains(&TypeVariable { name: name.clone() }) =>
        {
            type_var_to_ty
                .get(&TypeVariable { name: name.clone() })
                .unwrap()
                .clone()
        }
        Type::ImmutablePointer(pointee_ty) => Type::ImmutablePointer(Box::new(
            rewrite_type_variables(ty_vars, type_var_to_ty, pointee_ty.as_ref()),
        )),
        Type::MutablePointer(pointee_ty) => Type::MutablePointer(Box::new(rewrite_type_variables(
            ty_vars,
            type_var_to_ty,
            pointee_ty.as_ref(),
        ))),
        Type::Function(f) => {
            let arg_actual_types = f
                .params
                .iter()
                .map(|p| rewrite_type_variables(ty_vars, type_var_to_ty, p))
                .collect::<Vec<_>>();
            let ret_actual_type = rewrite_type_variables(ty_vars, type_var_to_ty, &f.return_type);
            Type::Function(FunctionType {
                params: arg_actual_types,
                return_type: Box::new(ret_actual_type),
            })
        }
        _ => ty.clone(),
    }
}
