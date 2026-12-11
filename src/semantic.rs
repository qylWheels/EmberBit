use crate::ast;
use crate::types;
use ego_tree::NodeId;
use ego_tree::NodeRef;
use ego_tree::Tree;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub enum SemanticError {
    NoType(String),
    UnknownType(String),
    UnboundedIdentifier(String),
    IncompatibleType(String),
    ArrayElemType(String),
    Variable(String),
    IndexType(String),
    SliceType(String),
    ArgumentType(Vec<SemanticError>),
    DuplicateField(String),
    MissingField(String),
    Assignable(String),
    InvalidMethodSignature(String),
    MethodCallWithoutDotOrArrow(String),
    InterfaceMethodParamType(String),
    InterfaceMethodNotAllImplemented(String),
}

pub type Result<T> = std::result::Result<T, SemanticError>;

type Visibility = ast::Visibility;

#[derive(Debug, Clone)]
pub struct IdentifierProperties {
    pub ty: types::Type,
    pub variable: bool,
}

#[derive(Debug)]
pub struct SemanticChecker {
    /// Struct type information.
    struct_type_info: HashMap<String, ast::StructDefinition>,

    /// Interface information.
    interface_info: HashMap<String, ast::InterfaceDefinition>,

    /// Type of expression.
    pub type_of_expr: HashMap<ast::Expression, types::Type>,

    /// Log instantiated function templates.
    pub instantiated_func_templates: HashMap<String, HashSet<types::FunctionType>>,

    /// Used function types. For convenience in code generation.
    used_func_types: HashSet<types::FunctionType>,
}

impl SemanticChecker {
    pub fn new() -> Self {
        Self {
            struct_type_info: HashMap::new(),
            interface_info: HashMap::new(),
            type_of_expr: HashMap::new(),
            instantiated_func_templates: HashMap::new(),
            used_func_types: HashSet::new(),
        }
    }

    pub fn get_type_of_expression(&self, expr: &ast::Expression) -> Option<&types::Type> {
        self.type_of_expr.get(expr)
    }

    pub fn get_struct_type_info(&self, struct_name: &str) -> Option<&ast::StructDefinition> {
        self.struct_type_info.get(struct_name)
    }

    pub fn get_type_of_function(
        &self,
        func: &ast::FunctionDefinition,
    ) -> Result<types::FunctionType> {
        let param_types = func
            .params
            .iter()
            .map(|(_, ty)| ty.clone())
            .collect::<Vec<_>>();
        let return_type = func.return_type.clone();
        Ok(types::FunctionType {
            params: param_types,
            return_type: Box::new(return_type),
        })
    }

    pub fn get_instantiated_func_template(
        &self,
        ft_name: &str,
    ) -> Option<&HashSet<types::FunctionType>> {
        self.instantiated_func_templates.get(ft_name)
    }

    pub fn get_used_func_types(&self) -> &HashSet<types::FunctionType> {
        &self.used_func_types
    }

    pub fn type_annotation_to_type(&self, type_annotation: &types::Type) -> Result<types::Type> {
        Ok(type_annotation.clone())
    }

    /// Find the identifier properties in the context, starting from ctx,
    /// and moving up along the scope chain.
    ///
    /// Returns None if the identifier is not found.
    pub fn find_identifier_properties<'a>(
        &self,
        ctx: NodeRef<'a, HashMap<String, IdentifierProperties>>,
        name: &str,
    ) -> Option<&'a IdentifierProperties> {
        let mut ctx = ctx;
        loop {
            let props_opt = ctx.value().get(name);
            if props_opt.is_some() {
                break Some(props_opt.unwrap());
            }
            let ctx_opt = ctx.parent();
            if ctx_opt.is_none() {
                break None;
            }
            ctx = ctx_opt.unwrap();
        }
    }

    pub fn check_module(&mut self, ast: &ast::Module) -> Result<()> {
        // Collect all top definitions into context first.
        let mut ctx_tree = Tree::new(HashMap::new());
        for topdef in &ast.top_definitions {
            match topdef {
                ast::TopDefinition::Import(_i) => {}
                ast::TopDefinition::Struct(s) => {
                    // Insert struct type into context.
                    self.struct_type_info.insert(s.name.clone(), s.clone());
                }
                ast::TopDefinition::Interface(i) => {
                    self.interface_info.insert(i.name.clone(), i.clone());
                }
                ast::TopDefinition::Function(f) => {
                    let annotated_param_types: Vec<types::Type> = f
                        .params
                        .iter()
                        .map(|(_, ty)| self.type_annotation_to_type(ty))
                        .collect::<Result<Vec<_>>>()?;
                    let annotated_return_type = self.type_annotation_to_type(&f.return_type)?;
                    let func_type = types::Type::Function(types::FunctionType {
                        params: annotated_param_types,
                        return_type: Box::new(annotated_return_type.clone()),
                    });
                    ctx_tree.root_mut().value().insert(
                        f.name.clone(),
                        IdentifierProperties {
                            ty: func_type.clone(),
                            variable: false,
                        },
                    );
                }
                ast::TopDefinition::FunctionTemplate(ft) => {
                    let annotated_param_types = ft
                        .def
                        .params
                        .iter()
                        .map(|(_, ty)| ty.clone())
                        .collect::<Vec<_>>();
                    let annotated_return_type = ft.def.return_type.clone();
                    let func_template_type =
                        types::Type::FunctionTemplate(types::FunctionTemplateType {
                            type_variables: ft.type_variables.clone(),
                            params: annotated_param_types,
                            return_type: Box::new(annotated_return_type.clone()),
                        });
                    ctx_tree.root_mut().value().insert(
                        ft.def.name.clone(),
                        IdentifierProperties {
                            ty: func_template_type.clone(),
                            variable: false,
                        },
                    );
                }
            }
        }

        for topdef in &ast.top_definitions {
            match topdef {
                ast::TopDefinition::Import(i) => self.check_import(i)?,
                ast::TopDefinition::Struct(s) => {
                    self.check_struct(s, ctx_tree.root_mut().append(HashMap::new()).as_ref())?
                }
                ast::TopDefinition::Interface(i) => {
                    // Ensure first parameter in every method in interface
                    // has type "Self".
                    for method in &i.method_sigs {
                        let matches_const_ptr = matches!(
                            &method.params[0].1,
                            types::Type::ImmutablePointer(ty)
                                if matches!(&**ty, types::Type::Trivial(types::TrivialType { name })
                                    if name == "Self")
                        );
                        let matches_var_ptr = matches!(
                            &method.params[0].1,
                            types::Type::MutablePointer(ty)
                                if matches!(&**ty, types::Type::Trivial(types::TrivialType { name })
                                    if name == "Self")
                        );
                        if method.params.is_empty() || (!matches_const_ptr && !matches_var_ptr) {
                            return Err(SemanticError::InterfaceMethodParamType(format!(
                                "First parameter of method {} must have type \"Self\"",
                                method.name.clone()
                            )));
                        }
                    }
                }
                ast::TopDefinition::Function(f) => {
                    self.check_function(
                        f,
                        ctx_tree.root_mut().append(HashMap::new()).as_ref(),
                        None,
                    )?;
                }
                ast::TopDefinition::FunctionTemplate(ft) => {
                    self.check_function_template(
                        ft,
                        ctx_tree.root_mut().append(HashMap::new()).as_ref(),
                        None,
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn check_import(&mut self, _ast: &ast::ImportDefinition) -> Result<()> {
        Ok(())
    }

    pub fn check_struct(
        &mut self,
        struct_def: &ast::StructDefinition,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
    ) -> Result<()> {
        // Check struct fields, static methods, methods.
        // It is not allowed to use duplicate names.
        let mut names = HashSet::new();
        for (field_name, _) in &struct_def.fields {
            if names.contains(field_name) {
                return Err(SemanticError::DuplicateField(field_name.clone()));
            }
            names.insert(field_name.clone());
        }
        for static_method in &struct_def.static_methods {
            if names.contains(&static_method.name) {
                return Err(SemanticError::DuplicateField(static_method.name.clone()));
            }
            names.insert(static_method.name.clone());
        }
        for method in &struct_def.methods {
            if names.contains(&method.name) {
                return Err(SemanticError::DuplicateField(method.name.clone()));
            }
            names.insert(method.name.clone());
        }
        for (_, method_impls) in &struct_def.interfaces {
            for method_impl in method_impls {
                if names.contains(&method_impl.name) {
                    return Err(SemanticError::DuplicateField(method_impl.name.clone()));
                }
                names.insert(method_impl.name.clone());
            }
        }

        // Check static methods.
        for static_method in &struct_def.static_methods {
            self.check_function(static_method, ctx, Some(&struct_def.name))?;
        }

        // Check methods.
        for method in &struct_def.methods {
            self.check_method(method, ctx, &struct_def.name)?;
        }

        // Check interface methods.
        for (interface_name, method_impls) in &struct_def.interfaces {
            // Check if all interface methods are implemented correctly and no extra methods.
            let sigs =
                self.interface_info
                    .get(interface_name)
                    .ok_or(SemanticError::UnknownType(format!(
                        "Interface {} is not defined.",
                        interface_name.clone()
                    )))?
                    .method_sigs
                    .iter()
                    .map(|sig| ast::FunctionSignature {
                        name: sig.name.clone(),
                        params: sig
                            .params
                            .iter()
                            .map(|(name, ty)| match ty {
                                types::Type::ImmutablePointer(ty) => match &**ty {
                                    types::Type::Trivial(types::TrivialType {
                                        name: type_name,
                                    }) if type_name == "Self" => (
                                        name.clone(),
                                        types::Type::ImmutablePointer(Box::new(
                                            types::Type::Trivial(types::TrivialType {
                                                name: struct_def.name.clone(),
                                            }),
                                        )),
                                    ),
                                    _ => (name.clone(), (**ty).clone()),
                                },
                                types::Type::MutablePointer(ty) => match &**ty {
                                    types::Type::Trivial(types::TrivialType {
                                        name: type_name,
                                    }) if type_name == "Self" => (
                                        name.clone(),
                                        types::Type::MutablePointer(Box::new(
                                            types::Type::Trivial(types::TrivialType {
                                                name: struct_def.name.clone(),
                                            }),
                                        )),
                                    ),
                                    _ => (name.clone(), (**ty).clone()),
                                },
                                _ => (name.clone(), ty.clone()),
                            })
                            .collect(),
                        return_type: sig.return_type.clone(),
                    })
                    .collect::<HashSet<_>>();
            let impls = method_impls
                .iter()
                .map(|func| ast::FunctionSignature {
                    name: func.name.clone(),
                    params: func.params.clone(),
                    return_type: func.return_type.clone(),
                })
                .collect::<HashSet<_>>();
            if sigs != impls {
                return Err(SemanticError::InterfaceMethodNotAllImplemented(format!(
                    "Struct {} must implement all methods in interface {}.",
                    struct_def.name.clone(),
                    interface_name.clone()
                )));
            }

            // Check methods.
            for method in &struct_def.methods {
                self.check_method(method, ctx, &struct_def.name)?;
            }
        }

        Ok(())
    }

    fn check_method(
        &mut self,
        ast: &ast::FunctionDefinition,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
        curr_struct_scope: &str,
    ) -> Result<types::FunctionType> {
        // Method must have at least one parameter.
        if ast.params.is_empty() {
            return Err(SemanticError::InvalidMethodSignature(format!(
                "Method {} must have at least one parameter.",
                ast.name.clone()
            )));
        }

        // Check if type of first parameter is pointer to struct name.
        let (_, first_param_type) = ast.params[0].clone();
        if first_param_type
            != types::Type::ImmutablePointer(Box::new(types::Type::Trivial(types::TrivialType {
                name: curr_struct_scope.to_string(),
            })))
            && first_param_type
                != types::Type::MutablePointer(Box::new(types::Type::Trivial(types::TrivialType {
                    name: curr_struct_scope.to_string(),
                })))
        {
            return Err(SemanticError::InvalidMethodSignature(format!(
                "First parameter of method {} must be pointer to struct name.",
                ast.name.clone()
            )));
        }

        // Check function.
        let func_type = self.check_function(ast, ctx, Some(curr_struct_scope))?;

        Ok(func_type)
    }

    pub fn check_function(
        &mut self,
        ast: &ast::FunctionDefinition,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
        curr_struct_scope: Option<&str>,
    ) -> Result<types::FunctionType> {
        let mut curr_ctx_tree = ctx.tree().clone();
        let mut ctx_id = ctx.id();

        // Get parameter names.
        let param_names = ast
            .params
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();

        // Get annotated parameter types.
        let annotated_param_types: Vec<types::Type> = ast
            .params
            .iter()
            .map(|(_, ty)| {
                if curr_struct_scope.is_some() {
                    match ty {
                        types::Type::Trivial(types::TrivialType { name }) if name == "Self" => {
                            Ok(types::Type::Trivial(types::TrivialType {
                                name: curr_struct_scope.unwrap().to_string(),
                            }))
                        }
                        _ => self.type_annotation_to_type(ty),
                    }
                } else {
                    self.type_annotation_to_type(ty)
                }
            })
            .collect::<Result<Vec<_>>>()?;

        // Get return type.
        let annotated_return_type = match curr_struct_scope {
            Some(struct_name) => match &ast.return_type {
                types::Type::Trivial(types::TrivialType { name }) if name == "Self" => {
                    Ok(types::Type::Trivial(types::TrivialType {
                        name: struct_name.to_string(),
                    }))
                }
                _ => self.type_annotation_to_type(&ast.return_type),
            },
            None => self.type_annotation_to_type(&ast.return_type),
        }?;

        let params = param_names
            .iter()
            .zip(&annotated_param_types)
            .map(|(name, ty)| (name.clone(), ty.clone()))
            .collect::<Vec<_>>();

        // Add parameters to context.
        for (name, ty) in params.iter() {
            curr_ctx_tree.get_mut(ctx_id).unwrap().value().insert(
                name.clone(),
                IdentifierProperties {
                    ty: ty.clone(),
                    variable: true,
                },
            );
        }

        // Check function body.
        for stmt in &ast.body {
            (curr_ctx_tree, ctx_id) = self.check_statement(
                stmt,
                curr_ctx_tree.get(ctx_id).unwrap(),
                curr_struct_scope,
                &annotated_return_type,
            )?;
        }

        // Check if last statement is return statement.
        let last_stmt = ast
            .body
            .last()
            .ok_or_else(|| SemanticError::IncompatibleType("Empty function body".into()))?;
        if !matches!(last_stmt, ast::Statement::Return(_)) {
            return Err(SemanticError::IncompatibleType(format!(
                "Function {} must end with a return statement",
                ast.name
            )));
        }

        let ty = types::FunctionType {
            params: params.iter().map(|(_, ty)| ty.clone()).collect(),
            return_type: Box::new(annotated_return_type),
        };

        self.used_func_types.insert(ty.clone());

        Ok(ty)
    }

    fn check_function_template(
        &mut self,
        ast: &ast::FunctionTemplateDefinition,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
        curr_struct_scope: Option<&str>,
    ) -> Result<types::FunctionTemplateType> {
        let func_type = self.check_function(&ast.def, ctx, curr_struct_scope)?;
        Ok(types::FunctionTemplateType {
            type_variables: ast.type_variables.clone(),
            params: func_type.params,
            return_type: func_type.return_type,
        })
    }

    pub fn check_statement(
        &mut self,
        ast: &ast::Statement,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
        curr_struct_scope: Option<&str>,
        annotated_return_type: &types::Type,
    ) -> Result<(Tree<HashMap<String, IdentifierProperties>>, NodeId)> {
        match ast {
            ast::Statement::ConstDef(ast::ConstDefStatement { name, ty, expr }) => {
                let expr_type = self.check_expression(expr, ctx, curr_struct_scope)?;

                // It is forbidden to assign function template to constant.
                if matches!(expr_type, types::Type::FunctionTemplate(_)) {
                    return Err(SemanticError::IncompatibleType(format!(
                        "Function template cannot be assigned to constant",
                    )));
                }

                if let Some(ty) = ty {
                    let annotation = self.type_annotation_to_type(ty)?;
                    if annotation != expr_type {
                        return Err(SemanticError::IncompatibleType(format!(
                            "Const statement has incompatible types {:?} (annotation) and {:?} (actual)",
                            annotation, expr_type
                        )));
                    }
                }
                let ctx_id = ctx.id();
                let mut new_ctx_tree = ctx.tree().clone();
                let mut new_ctx = new_ctx_tree.get_mut(ctx_id).unwrap();
                new_ctx.value().insert(
                    name.clone(),
                    IdentifierProperties {
                        ty: expr_type,
                        variable: false,
                    },
                );
                Ok((new_ctx_tree, ctx_id))
            }
            ast::Statement::VarDef(ast::VarDefStatement { name, ty, expr }) => {
                // It is not allowed to create variable reference on not-assignable expression.
                let expr_mutable = self.check_expression_mutable(expr, ctx, curr_struct_scope)?;
                if !expr_mutable {
                    return Err(SemanticError::Variable(
                        "Variable reference on non-assignable expression".into(),
                    ));
                }

                let expr_type = self.check_expression(expr, ctx, curr_struct_scope)?;

                // It is forbidden to assign function template to variable.
                if matches!(expr_type, types::Type::FunctionTemplate(_)) {
                    return Err(SemanticError::IncompatibleType(format!(
                        "Function template cannot be assigned to variable",
                    )));
                }

                if let Some(ty) = ty {
                    let annotation = self.type_annotation_to_type(ty)?;
                    if annotation != expr_type {
                        return Err(SemanticError::IncompatibleType(format!(
                            "Var statement has incompatible types {:?} (annotation) and {:?} (actual)",
                            annotation, expr_type
                        )));
                    }
                }
                let ctx_id = ctx.id();
                let mut new_ctx_tree = ctx.tree().clone();
                let mut new_ctx = new_ctx_tree.get_mut(ctx_id).unwrap();
                new_ctx.value().insert(
                    name.clone(),
                    IdentifierProperties {
                        ty: expr_type,
                        variable: true,
                    },
                );
                Ok((new_ctx_tree, ctx_id))
            }
            ast::Statement::Assignment(ast::AssignmentStatement { lhs, rhs }) => {
                if !self.check_expression_assignable(lhs, ctx, curr_struct_scope)? {
                    return Err(SemanticError::Variable(
                        "Assignment statement has non-variable lhs".into(),
                    ));
                }
                let lhs_type = self.check_expression(lhs, ctx, curr_struct_scope)?;
                let rhs_type = self.check_expression(rhs, ctx, curr_struct_scope)?;
                if lhs_type != rhs_type {
                    return Err(SemanticError::IncompatibleType(format!(
                        "Assignment statement has incompatible types {:?} (lhs) and {:?} (rhs)",
                        lhs_type, rhs_type
                    )));
                }
                Ok((ctx.tree().clone(), ctx.id()))
            }
            ast::Statement::If(ast::IfStatement {
                condition,
                then_branch,
                else_branch,
            }) => {
                // Check condition expression type.
                let cond_expr_type = self.check_expression(condition, ctx, curr_struct_scope)?;
                if cond_expr_type
                    != types::Type::Trivial(types::TrivialType {
                        name: "Bool".to_string(),
                    })
                {
                    return Err(SemanticError::IncompatibleType(format!(
                        "If statement requires Bool condition expression, but got {:?}",
                        cond_expr_type
                    )));
                }

                // Check then branch statements.
                let curr_ctx_id = ctx.id();
                let mut new_ctx_tree = ctx.tree().clone();
                let mut curr_ctx = new_ctx_tree.get_mut(curr_ctx_id).unwrap();
                let new_ctx = curr_ctx.append(HashMap::new());
                let mut new_ctx_id = new_ctx.id();
                for stmt in then_branch {
                    (new_ctx_tree, new_ctx_id) = self.check_statement(
                        stmt,
                        new_ctx_tree.get(new_ctx_id).unwrap(),
                        curr_struct_scope,
                        annotated_return_type,
                    )?;
                }

                // Check else branch statements.
                let curr_ctx_id = ctx.id();
                let mut new_ctx_tree = ctx.tree().clone();
                let mut curr_ctx = new_ctx_tree.get_mut(curr_ctx_id).unwrap();
                let new_ctx = curr_ctx.append(HashMap::new());
                let mut new_ctx_id = new_ctx.id();
                for stmt in else_branch {
                    (new_ctx_tree, new_ctx_id) = self.check_statement(
                        stmt,
                        new_ctx_tree.get(new_ctx_id).unwrap(),
                        curr_struct_scope,
                        annotated_return_type,
                    )?;
                }

                Ok((ctx.tree().clone(), ctx.id()))
            }
            ast::Statement::While(ast::WhileStatement { condition, body }) => {
                // Check condition expression type.
                let cond_expr_type = self.check_expression(condition, ctx, curr_struct_scope)?;
                if cond_expr_type
                    != types::Type::Trivial(types::TrivialType {
                        name: "Bool".to_string(),
                    })
                {
                    return Err(SemanticError::IncompatibleType(format!(
                        "While statement requires Bool condition expression, but got {:?}",
                        cond_expr_type
                    )));
                }

                // Check body statements.
                let curr_ctx_id = ctx.id();
                let mut new_ctx_tree = ctx.tree().clone();
                let mut curr_ctx = new_ctx_tree.get_mut(curr_ctx_id).unwrap();
                let new_ctx = curr_ctx.append(HashMap::new());
                let mut new_ctx_id = new_ctx.id();
                for stmt in body {
                    (new_ctx_tree, new_ctx_id) = self.check_statement(
                        stmt,
                        new_ctx_tree.get(new_ctx_id).unwrap(),
                        curr_struct_scope,
                        annotated_return_type,
                    )?;
                }

                Ok((ctx.tree().clone(), ctx.id()))
            }
            ast::Statement::Return(ast::ReturnStatement { expr }) => {
                let actual_return_type = self.check_expression(expr, ctx, curr_struct_scope)?;
                if actual_return_type != *annotated_return_type {
                    return Err(SemanticError::IncompatibleType(format!(
                        "Return statement has incompatible type {:?} (actual) vs {:?} (annotated)",
                        actual_return_type, annotated_return_type
                    )));
                }
                Ok((ctx.tree().clone(), ctx.id()))
            }
            ast::Statement::Expression(ast::ExpressionStatement { expr }) => {
                let _ = self.check_expression(expr, ctx, curr_struct_scope)?;
                Ok((ctx.tree().clone(), ctx.id()))
            }
        }
    }

    pub fn check_expression_assignable(
        &mut self,
        ast: &ast::Expression,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
        curr_struct_scope: Option<&str>,
    ) -> Result<bool> {
        match ast {
            ast::Expression::Identifier(ast::Identifier { name }) => {
                match self.find_identifier_properties(ctx, name) {
                    Some(props) => Ok(props.variable),
                    None => Err(SemanticError::UnboundedIdentifier(format!(
                        "Identifier {} is not declared",
                        name
                    ))),
                }
            }
            ast::Expression::Index(ast::IndexExpression { base, .. }) => {
                let base_type = self.check_expression(base, ctx, curr_struct_scope)?;
                let variable = match base_type {
                    types::Type::Array(_) | types::Type::Slice(_) => {
                        self.check_expression_assignable(base, ctx, curr_struct_scope)?
                    }
                    _ => false,
                };
                return Ok(variable);
            }
            ast::Expression::FieldAccess(ast::FieldAccessExpression { base, field }) => {
                // Check if base is assignable.
                if !self.check_expression_assignable(base, ctx, curr_struct_scope)? {
                    return Ok(false);
                }

                let base_type = self.check_expression(base, ctx, curr_struct_scope)?;

                // Get struct actual type.
                let struct_type = match &base_type {
                    types::Type::Trivial(ty) => self.struct_type_info.get(&ty.name).ok_or(
                        SemanticError::IncompatibleType(
                            "Field access expression has non-struct type".into(),
                        ),
                    )?,
                    _ => Err(SemanticError::IncompatibleType(
                        "Field access expression has non-struct type".into(),
                    ))?,
                };

                // Check if field is in struct.
                struct_type
                    .fields
                    .iter()
                    .find(|(name, _)| name == &field.name)
                    .map(|(name, _)| name.clone())
                    .ok_or(SemanticError::UnboundedIdentifier(format!(
                        "Field {} is not defined",
                        field.name
                    )))?;

                return Ok(true);
            }
            _ => Ok(false),
        }
    }

    fn check_expression_addressable(
        &mut self,
        expr: &ast::Expression,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
    ) -> Result<bool> {
        match expr {
            ast::Expression::Identifier(_) => Ok(true),
            _ => Ok(false),
        }
    }

    pub fn check_expression_mutable(
        &mut self,
        expr: &ast::Expression,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
        curr_struct_scope: Option<&str>,
    ) -> Result<bool> {
        match expr {
            ast::Expression::FieldAccess(ast::FieldAccessExpression { base, field: _ }) => {
                Ok(self.check_expression_mutable(base, ctx, curr_struct_scope)?)
            }
            ast::Expression::Identifier(ast::Identifier { name }) => {
                match self.find_identifier_properties(ctx, name) {
                    Some(props) => Ok(props.variable),
                    None => Err(SemanticError::UnboundedIdentifier(format!(
                        "Identifier {} is not declared",
                        name
                    ))),
                }
            }
            // Bool literal, Integer literal, address of expression and struct expression
            // must be mutable, or we can't assign it to var.
            // Binary expression and call expression always constructs a new value,
            // so they must be mutable.
            ast::Expression::Bool(_)
            | ast::Expression::Integer(_)
            | ast::Expression::Binary(_)
            | ast::Expression::Struct(_)
            | ast::Expression::AddressOfImmutable(_)
            | ast::Expression::AddressOfMutable(_)
            | ast::Expression::Call(_) => Ok(true),
            other => {
                unimplemented!("We won't implement {:?} now", other)
            }
        }
    }

    pub fn check_expression(
        &mut self,
        ast: &ast::Expression,
        ctx: NodeRef<HashMap<String, IdentifierProperties>>,
        curr_struct_scope: Option<&str>,
    ) -> Result<types::Type> {
        let key = ast.clone();
        match ast {
            ast::Expression::Array(ast::ArrayExpression { elements }) => {
                let types = elements
                    .iter()
                    .map(|e| self.check_expression(e, ctx, curr_struct_scope))
                    .collect::<Result<Vec<_>>>()?;
                if types.is_empty() {
                    return Err(SemanticError::ArrayElemType(
                        "Array isn't allowed to be empty".into(),
                    ));
                }
                let type_set: HashSet<&types::Type> = types.iter().collect();
                if type_set.len() > 1 {
                    return Err(SemanticError::ArrayElemType(
                        "Array expression has elements of different types".into(),
                    ));
                }
                let ty = types::Type::Array(types::ArrayType {
                    elem_type: Box::new(types[0].clone()),
                    size: elements.len() as i64,
                });
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::Tuple(ast::TupleExpression { elements }) => {
                let types = elements
                    .iter()
                    .map(|e| self.check_expression(e, ctx, curr_struct_scope))
                    .collect::<Result<Vec<_>>>()?;
                let ty = types::Type::Tuple(types::TupleType { elem_types: types });
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::Index(ast::IndexExpression { base, index }) => {
                let base_type = self.check_expression(base, ctx, curr_struct_scope)?;
                let elem_type = match base_type {
                    types::Type::Array(types::ArrayType { elem_type, .. }) => *elem_type,
                    types::Type::Slice(types::SliceType { elem_type, .. }) => *elem_type,
                    other => {
                        return Err(SemanticError::IncompatibleType(format!(
                            "Base expression must be of type Array or Slice, but {:?} is given",
                            other
                        )));
                    }
                };
                let index_type = self.check_expression(index, ctx, curr_struct_scope)?;
                if !matches!(&index_type, types::Type::Trivial(types::TrivialType { name }) if name == "i32")
                {
                    return Err(SemanticError::IndexType(format!(
                        "Index must be of type i32, but {:?} is given",
                        index_type
                    )));
                }
                self.type_of_expr.insert(key, elem_type.clone());
                Ok(elem_type)
            }
            ast::Expression::Slice(ast::SliceExpression { base, start, end }) => {
                let base_type = self.check_expression(base, ctx, curr_struct_scope)?;
                let start_type = self.check_expression(start, ctx, curr_struct_scope)?;
                let end_type = self.check_expression(end, ctx, curr_struct_scope)?;

                let elem_type = match &base_type {
                    types::Type::Array(types::ArrayType { elem_type, .. }) => {
                        elem_type.as_ref().clone()
                    }
                    other => {
                        return Err(SemanticError::SliceType(format!(
                            "Slice base must be of type ArrayType, but {:?} is given",
                            other
                        )));
                    }
                };

                if !matches!(&start_type, types::Type::Trivial(types::TrivialType { name }) if name == "i32")
                {
                    return Err(SemanticError::SliceType(format!(
                        "Slice start must be of type i32, but {:?} is given",
                        start_type
                    )));
                }
                if !matches!(&end_type, types::Type::Trivial(types::TrivialType { name }) if name == "i32")
                {
                    return Err(SemanticError::SliceType(format!(
                        "Slice end must be of type i32, but {:?} is given",
                        end_type
                    )));
                }

                let ty = types::Type::Slice(types::SliceType {
                    elem_type: Box::new(elem_type),
                });

                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::Binary(ast::BinaryExpression { lhs, rhs, op }) => {
                let lhs_type = self.check_expression(lhs, ctx, curr_struct_scope)?;
                let rhs_type = self.check_expression(rhs, ctx, curr_struct_scope)?;
                if lhs_type != rhs_type {
                    return Err(SemanticError::IncompatibleType(format!(
                        "Binary expression {:?} has incompatible types {:?} and {:?}",
                        op, lhs_type, rhs_type
                    )));
                }

                // Check if lhs and rhs are of type i32.
                let is_integer_type = |id: &str, ty: &types::Type| {
                    let err = SemanticError::IncompatibleType(format!(
                        "Binary expression {} must be of type i32, but {:?} is given",
                        id, ty
                    ));
                    match ty {
                        types::Type::Trivial(types::TrivialType { name }) if name == "i32" => {
                            Ok(())
                        }
                        _ => Err(err),
                    }
                };
                is_integer_type("lhs", &lhs_type)?;
                is_integer_type("rhs", &rhs_type)?;

                let ty = match op {
                    ast::BinaryOp::Add
                    | ast::BinaryOp::Sub
                    | ast::BinaryOp::Mul
                    | ast::BinaryOp::Div => lhs_type,

                    ast::BinaryOp::Eq
                    | ast::BinaryOp::Ne
                    | ast::BinaryOp::Lt
                    | ast::BinaryOp::Gt
                    | ast::BinaryOp::Le
                    | ast::BinaryOp::Ge => types::Type::Trivial(types::TrivialType {
                        name: "Bool".to_string(),
                    }),
                };

                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::Integer(ast::IntegerLiteral { value: _ }) => {
                let ty = types::Type::Trivial(types::TrivialType {
                    name: "i32".to_string(),
                });
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::Bool(ast::BoolLiteral { value: _ }) => {
                let ty = types::Type::Trivial(types::TrivialType {
                    name: "Bool".to_string(),
                });
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::Identifier(ast::Identifier { name }) => {
                let props_opt = self.find_identifier_properties(ctx, name);
                if props_opt.is_none() {
                    return Err(SemanticError::UnboundedIdentifier(format!(
                        "Identifier {} is not declared",
                        name
                    )));
                }
                let ty = props_opt.unwrap().ty.clone();
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::Call(ast::CallExpression { callee, args }) => {
                let callee_type = self.check_expression(callee, ctx, curr_struct_scope)?;
                if !matches!(&callee_type, types::Type::Function(_))
                    && !matches!(&callee_type, types::Type::FunctionTemplate(_))
                    && !matches!(&callee_type, types::Type::Method(_))
                    && !matches!(&callee_type, types::Type::StaticMethod(_))
                {
                    return Err(SemanticError::IncompatibleType(format!(
                        "Callee expression must be of type Function, Method, or StaticMethod, but {:?} is given",
                        callee_type
                    )));
                }

                // Infer parameter types of the explicit arguments.
                let arg_types = args
                    .iter()
                    .map(|arg| self.check_expression(arg, ctx, curr_struct_scope))
                    .collect::<Result<Vec<_>>>()?;

                let ty = match callee_type {
                    types::Type::Function(func_type) => {
                        // Check if the number of arguments matches the number of parameters.
                        let expected_arg_count = func_type.params.len();
                        let given_arg_count = arg_types.len();
                        if given_arg_count != expected_arg_count {
                            return Err(SemanticError::IncompatibleType(format!(
                                "Function has {} parameters, but {} arguments are given",
                                expected_arg_count, given_arg_count
                            )));
                        }

                        // Check if the args types match.
                        if arg_types != func_type.params {
                            return Err(SemanticError::IncompatibleType(format!(
                                "Function has incompatible parameter types: {:?}(declared) vs {:?}(given)",
                                &arg_types, &func_type.params
                            )));
                        }

                        let ty = *(func_type.return_type.clone());
                        ty
                    }
                    types::Type::FunctionTemplate(ft_type) => {
                        let ft_name = match &**callee {
                            ast::Expression::Identifier(ast::Identifier { name }) => name.clone(),
                            _ => unreachable!(
                                "Function template must be called exactly by identifier"
                            ),
                        };

                        // Check if the number of arguments matches the number of parameters.
                        let expected_arg_count = ft_type.params.len();
                        let given_arg_count = arg_types.len();
                        if given_arg_count != expected_arg_count {
                            return Err(SemanticError::IncompatibleType(format!(
                                "Function has {} parameters, but {} arguments are given",
                                expected_arg_count, given_arg_count
                            )));
                        }

                        // A map to map type variables to actual types.
                        let mut type_var_to_ty = HashMap::new();

                        // Check if the args types match.
                        for (param_ty, arg_ty) in ft_type.params.iter().zip(&arg_types) {
                            match param_ty {
                                types::Type::Trivial(types::TrivialType { name })
                                    if ft_type
                                        .type_variables
                                        .contains(&types::TypeVariable { name: name.clone() }) =>
                                {
                                    type_var_to_ty.insert(
                                        types::TypeVariable { name: name.clone() },
                                        arg_ty.clone(),
                                    );
                                    // TODO: Add generic bound check.
                                }
                                _ => {
                                    if param_ty != arg_ty {
                                        return Err(SemanticError::IncompatibleType(format!(
                                            "Function template has incompatible parameter types: {:?}(declared) vs {:?}(given)",
                                            &ft_type.params, &arg_types
                                        )));
                                    }
                                }
                            }
                        }

                        // Instantiate the function template.
                        let instantiated_param_types = ft_type
                            .params
                            .iter()
                            .map(|ty| {
                                types::rewrite_type_variables(
                                    &ft_type.type_variables.iter().map(|v| v.clone()).collect(),
                                    &type_var_to_ty,
                                    ty,
                                )
                            })
                            .collect::<Vec<_>>();
                        let instantiated_return_type = types::rewrite_type_variables(
                            &ft_type.type_variables.iter().map(|v| v.clone()).collect(),
                            &type_var_to_ty,
                            &ft_type.return_type,
                        );
                        let instantiated_ft_type = types::FunctionType {
                            params: instantiated_param_types,
                            return_type: Box::new(instantiated_return_type.clone()),
                        };
                        // Update type of callee expression, because it is not allowed
                        // to have FunctionTemplateType in result.
                        self.type_of_expr.insert(
                            (**callee).clone(),
                            types::Type::Function(instantiated_ft_type.clone()),
                        );

                        // Add instantiated function template to the map.
                        self.instantiated_func_templates
                            .entry(ft_name.clone())
                            .and_modify(|set| {
                                set.insert(instantiated_ft_type.clone());
                            })
                            .or_insert(HashSet::from([instantiated_ft_type.clone()]));

                        // Add used function type.
                        self.used_func_types.insert(instantiated_ft_type.clone());

                        // if any type variable is in return type, rewrite it to exact type.
                        let ty = instantiated_return_type.clone();
                        ty
                    }
                    types::Type::Method(method_type) => {
                        // It is forbidden to call a method without a "." or "->".
                        if !matches!(**callee, ast::Expression::FieldAccess(_))
                            && !matches!(**callee, ast::Expression::PointerFieldAccess(_))
                        {
                            return Err(SemanticError::MethodCallWithoutDotOrArrow(format!(
                                "Method must be called with a '.' or '->'",
                            )));
                        }

                        // Check if the number of arguments matches the number of parameters.
                        let expected_arg_count = method_type.params.len();
                        let given_arg_count = arg_types.len();
                        if given_arg_count + 1 != expected_arg_count {
                            return Err(SemanticError::IncompatibleType(format!(
                                "Method has {} parameters, but {} arguments are given",
                                expected_arg_count, given_arg_count
                            )));
                        }

                        // Check if the args types match.
                        if arg_types != method_type.params[1..] {
                            return Err(SemanticError::IncompatibleType(format!(
                                "Method has incompatible parameter types: {:?}(declared) vs {:?}(given)",
                                &arg_types, &method_type.params
                            )));
                        }

                        let ty = *(method_type.return_type.clone());
                        ty
                    }
                    types::Type::StaticMethod(static_method_type) => {
                        // Check if the number of arguments matches the number of parameters.
                        let expected_arg_count = static_method_type.params.len();
                        let given_arg_count = arg_types.len();
                        if given_arg_count != expected_arg_count {
                            return Err(SemanticError::IncompatibleType(format!(
                                "Function has {} parameters, but {} arguments are given",
                                expected_arg_count, given_arg_count
                            )));
                        }

                        // Check if the args types match.
                        if arg_types != static_method_type.params {
                            return Err(SemanticError::IncompatibleType(format!(
                                "Function has incompatible parameter types: {:?}(declared) vs {:?}(given)",
                                &arg_types, &static_method_type.params
                            )));
                        }

                        let ty = *(static_method_type.return_type.clone());
                        ty
                    }
                    _ => unreachable!(),
                };

                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::Struct(ast::StructExpression { name, fields }) => {
                // Get struct type information by name.
                let struct_def = self.struct_type_info.get(name).ok_or_else(|| {
                    SemanticError::NoType(format!("Type {} is not defined", name))
                })?;
                let struct_name = struct_def.name.clone();
                let struct_fields = struct_def.fields.clone();

                // It is not allowed to give the same field more than once.
                let mut provided_field_names = HashSet::new();
                for (field_name, _) in fields.iter() {
                    if !provided_field_names.insert(field_name.clone()) {
                        return Err(SemanticError::DuplicateField(field_name.clone()));
                    }
                }

                // Every field of the struct must be given.
                for (field_name, _) in &struct_fields {
                    if !provided_field_names.contains(field_name) {
                        return Err(SemanticError::MissingField(format!(
                            "Struct {} is missing field {}",
                            struct_name, field_name
                        )));
                    }
                }

                // Infer type of each field expression.
                let field_types = fields
                    .iter()
                    .map(|(_, expr)| self.check_expression(expr, ctx, Some(&struct_name)))
                    .collect::<Result<Vec<_>>>()?;

                // Check if the field types match the declared types.
                for ((name, _), ty) in fields.iter().zip(field_types.iter()) {
                    let field_annotated_type = &struct_fields
                        .iter()
                        .find(|(n, _)| n == name)
                        .ok_or_else(|| {
                            SemanticError::UnboundedIdentifier(format!(
                                "Field {} is not defined",
                                name
                            ))
                        })?
                        .1;
                    if *ty != *field_annotated_type {
                        return Err(SemanticError::IncompatibleType(format!(
                            "Field {} has incompatible type {:?} (annotated) vs {:?} (given)",
                            name, field_annotated_type, ty
                        )));
                    }
                }

                let ty = types::Type::Trivial(types::TrivialType { name: struct_name });
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::AddressOfImmutable(expr) => {
                let addressability = self.check_expression_addressable(expr, ctx)?;
                if !addressability {
                    return Err(SemanticError::Assignable(format!(
                        "Immutable pointer must be created from addressable expression",
                    )));
                }
                let base_type = self.check_expression(expr, ctx, curr_struct_scope)?;
                let ty = types::Type::ImmutablePointer(Box::new(base_type));
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::AddressOfMutable(expr) => {
                let mutability = self.check_expression_mutable(expr, ctx, curr_struct_scope)?;
                if !mutability {
                    return Err(SemanticError::Variable(format!(
                        "Mutable pointer must be created from mutable variable",
                    )));
                }
                let addressability = self.check_expression_addressable(expr, ctx)?;
                if !addressability {
                    return Err(SemanticError::Assignable(format!(
                        "Mutable pointer must be created from addressable expression",
                    )));
                }
                let base_type = self.check_expression(expr, ctx, curr_struct_scope)?;
                let ty = types::Type::MutablePointer(Box::new(base_type));
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::FieldAccess(ast::FieldAccessExpression { base, field })
            | ast::Expression::PointerFieldAccess(ast::PointerFieldAccessExpression {
                base,
                field,
            }) => {
                // Check type of base expression.
                let base_type = self.check_expression(base, ctx, curr_struct_scope)?;
                let struct_name = match base_type {
                    types::Type::Trivial(types::TrivialType { name }) => name,
                    types::Type::ImmutablePointer(base_type)
                    | types::Type::MutablePointer(base_type) => match &*base_type {
                        types::Type::Trivial(types::TrivialType { name }) => name.clone(),
                        _ => Err(SemanticError::IncompatibleType(format!(
                            "Base pointer expression must point to TrivialType, but {:?} is given",
                            base_type
                        )))?,
                    },
                    _ => Err(SemanticError::IncompatibleType(format!(
                        "Base expression must be of type struct or pointer to struct, but {:?} is given",
                        base_type
                    )))?,
                };

                // Get struct type information by name.
                let struct_def = self.struct_type_info.get(&struct_name).ok_or_else(|| {
                    SemanticError::NoType(format!("Type {} is not defined", &struct_name))
                })?;

                // Check if field or method exists.
                let field_exists = struct_def
                    .fields
                    .iter()
                    .any(|(name, _)| name == &field.name);
                let method_exists = struct_def.methods.iter().any(|f| f.name == field.name);
                let interface_method_exists = struct_def
                    .interfaces
                    .iter()
                    .any(|interface| interface.1.iter().any(|f| f.name == field.name));
                let ty = match (field_exists, method_exists, interface_method_exists) {
                    (true, false, false) => {
                        // Get field definition.
                        let (_field_name, field_type) = &struct_def
                            .fields
                            .iter()
                            .find(|(name, _)| name == &field.name)
                            .unwrap();

                        // Get field type.
                        field_type.clone()
                    }
                    (false, true, false) => {
                        // Get method definition.
                        let method = struct_def
                            .methods
                            .iter()
                            .find(|f| f.name == field.name)
                            .unwrap();

                        // Get method type.
                        types::Type::Method(self.get_type_of_function(method)?)
                    }
                    (false, false, true) => {
                        // Get interface method definition.
                        let interface_methods = struct_def
                            .interfaces
                            .iter()
                            .find(|interface| {
                                interface.1.iter().find(|f| f.name == field.name).is_some()
                            })
                            .unwrap();
                        let interface_method = interface_methods
                            .1
                            .iter()
                            .find(|f| f.name == field.name)
                            .unwrap();

                        // Get interface method type.
                        types::Type::Method(self.get_type_of_function(interface_method)?)
                    }
                    _ => {
                        return Err(SemanticError::UnboundedIdentifier(format!(
                            "Field or method {} is not defined",
                            field.name.clone()
                        )));
                    }
                };

                // Store type of node.
                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
            ast::Expression::StaticMethodAccess(ast::StaticMethodAccessExpression {
                struct_name,
                method_name,
            }) => {
                // Check if struct exists.
                let struct_def = self
                    .struct_type_info
                    .get(&struct_name.name)
                    .ok_or_else(|| {
                        SemanticError::NoType(format!("Type {} is not defined", struct_name.name))
                    })?;

                // Check if static method exists.
                let method = struct_def
                    .static_methods
                    .iter()
                    .find(|f| f.name == method_name.name)
                    .ok_or(SemanticError::UnboundedIdentifier(format!(
                        "Method {} is not defined",
                        method_name.name.clone()
                    )))?;

                let method_type = self.get_type_of_function(method)?;
                let ty = types::Type::StaticMethod(method_type);

                self.type_of_expr.insert(key, ty.clone());
                Ok(ty)
            }
        }
    }
}
