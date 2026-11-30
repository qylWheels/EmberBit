use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    hash::Hash,
    rc::Rc,
};

use ego_tree::{NodeId, NodeMut, NodeRef, Tree};

use crate::ast;

#[derive(Debug, Clone)]
pub struct Array {
    pub elements: Vec<InnerMutableValueRef>,
    pub length: usize,
}

#[derive(Debug, Clone)]
pub struct Slice {
    pub array: InnerMutableValueRef,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone)]
pub struct Tuple {
    pub elements: Vec<InnerMutableValueRef>,
}

#[derive(Debug, Clone)]
pub struct Struct {
    pub fields: HashMap<String, InnerMutableValueRef>,
    pub methods: HashMap<String, InnerMutableValueRef>,
}

#[derive(Debug, Clone)]
pub struct Function {
    pub ast: *const ast::FunctionDefinition,
}

#[derive(Debug, Clone)]
pub enum Value {
    Bool(bool),
    Integer(i64),
    Array(Array),
    Slice(Slice),
    Tuple(Tuple),
    Struct(Struct),
    Function(Function),
}

#[derive(Debug, Clone)]
pub struct InnerMutableValueRef(Rc<RefCell<Value>>);

impl Hash for InnerMutableValueRef {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.0.as_ptr() as usize).hash(state);
    }
}

impl PartialEq for InnerMutableValueRef {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_ptr() == other.0.as_ptr()
    }
}

impl Eq for InnerMutableValueRef {}

#[derive(Debug)]
pub enum InterpretError {
    MissingMain,
    ReturnOutsideFunction,
}

pub type InterpretResult<T> = Result<T, InterpretError>;

struct StackFrame {
    pub func: InnerMutableValueRef,
}

pub struct Interpreter {
    pub struct_defs: HashMap<String, ast::StructDefinition>,
    pub function_defs: HashMap<String, ast::FunctionDefinition>,
    pub values: HashSet<InnerMutableValueRef>,
    pub stack: Vec<StackFrame>,
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new()
    }
}

impl Interpreter {
    /// Find the value in the context, starting from ctx, and moving up along the scope chain.
    ///
    /// Returns None if the value is not found.
    pub fn find_value<'a>(
        &self,
        ctx: NodeRef<'a, HashMap<String, InnerMutableValueRef>>,
        name: &str,
    ) -> Option<&'a InnerMutableValueRef> {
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

    pub fn new() -> Self {
        Self {
            struct_defs: HashMap::new(),
            function_defs: HashMap::new(),
            values: HashSet::new(),
            stack: Vec::new(),
        }
    }

    pub fn interpret_module(
        &mut self,
        module: &ast::Module,
    ) -> InterpretResult<InnerMutableValueRef> {
        let mut env_tree = Tree::new(HashMap::new());
        let mut env = env_tree.root_mut();

        for topdef in &module.top_definitions {
            match topdef {
                ast::TopDefinition::Import(_) => {}
                ast::TopDefinition::Struct(s) => {
                    self.struct_defs.insert(s.name.clone(), s.clone());
                }
                ast::TopDefinition::Function(f) => {
                    let value =
                        InnerMutableValueRef(Rc::new(RefCell::new(Value::Function(Function {
                            ast: f as *const ast::FunctionDefinition,
                        }))));
                    self.values.insert(value.clone());
                    env.value().insert(f.name.clone(), value);
                }
            }
        }

        let main_def = env
            .value()
            .get("main")
            .cloned()
            .ok_or(InterpretError::MissingMain)?;

        match *main_def.0.borrow() {
            Value::Function(Function { ast }) => {
                self.stack.push(StackFrame {
                    func: main_def.clone(),
                });
                let mut child_env = env.append(HashMap::new());
                return self
                    .interpret_function(unsafe { ast.as_ref().unwrap() }, child_env.as_ref());
            }
            _ => return Err(InterpretError::MissingMain),
        }
    }

    pub fn interpret_function(
        &mut self,
        func: &ast::FunctionDefinition,
        env: NodeRef<HashMap<String, InnerMutableValueRef>>,
    ) -> InterpretResult<InnerMutableValueRef> {
        let mut newenv_tree = env.tree().clone();
        for stmt in &func.body {
            let (result_tree, _id, retval) =
                self.interpret_statement(stmt, newenv_tree.get(env.id()).unwrap())?;
            newenv_tree = result_tree;
            if retval.is_some() {
                // Pop stack frame and return immediately.
                self.stack.pop();
                return Ok(retval.unwrap());
            }
        }
        let value = InnerMutableValueRef(Rc::new(RefCell::new(Value::Tuple(Tuple {
            elements: vec![],
        }))));
        self.values.insert(value.clone());
        Ok(value)
    }

    /// Option<InnerMutableValueRef>: Return value if any.
    pub fn interpret_statement(
        &mut self,
        stmt: &ast::Statement,
        env: NodeRef<HashMap<String, InnerMutableValueRef>>,
    ) -> InterpretResult<(
        Tree<HashMap<String, InnerMutableValueRef>>,
        NodeId,
        Option<InnerMutableValueRef>,
    )> {
        let mut newenv_tree = env.tree().clone();
        let mut newenv = newenv_tree.get_mut(env.id()).unwrap();
        match stmt {
            ast::Statement::ConstDef(s) => {
                let v = self.interpret_expression(&s.expr, newenv.as_ref())?;
                newenv.value().insert(s.name.clone(), v);
            }
            ast::Statement::VarDef(s) => {
                let v = self.interpret_expression(&s.expr, newenv.as_ref())?;
                newenv.value().insert(s.name.clone(), v);
            }
            ast::Statement::Assignment(s) => {
                let value = self.interpret_expression(&s.rhs, newenv.as_ref())?;
                let reference = self.interpret_lvalue_expression(&s.lhs, newenv)?;
                unsafe { *reference = value };
            }
            ast::Statement::If(s) => {
                let condition = self.interpret_expression(&s.condition, newenv.as_ref())?;
                match *(condition.0.borrow()) {
                    Value::Bool(b) => {
                        if b {
                            // Execute then branch.
                            let mut then_newenv_tree = newenv_tree.clone();
                            let mut curr_env = then_newenv_tree.get_mut(env.id()).unwrap();
                            let mut then_newenv = curr_env.append(HashMap::new());
                            for stmt in &s.then_branch {
                                let (result_tree, id, retval) =
                                    self.interpret_statement(stmt, then_newenv.as_ref())?;
                                then_newenv_tree = result_tree;
                                then_newenv = then_newenv_tree.get_mut(id).unwrap();
                                if retval.is_some() {
                                    // Reflect effect of assignment.
                                    return Ok((then_newenv_tree, env.id(), retval.clone()));
                                }
                            }

                            // Because there may be assignment in then branch,
                            // we must set newenv_tree to then_newenv_tree to
                            // exhibit the effect of assignment.
                            newenv_tree = then_newenv_tree;
                        } else {
                            // Execute else branch.
                            let mut else_newenv_tree = newenv_tree.clone();
                            let mut curr_env = else_newenv_tree.get_mut(env.id()).unwrap();
                            let mut else_newenv = curr_env.append(HashMap::new());
                            for stmt in &s.else_branch {
                                let (result_tree, id, retval) =
                                    self.interpret_statement(stmt, else_newenv.as_ref())?;
                                else_newenv_tree = result_tree;
                                else_newenv = else_newenv_tree.get_mut(id).unwrap();
                                if retval.is_some() {
                                    // Reflect effect of assignment.
                                    return Ok((else_newenv_tree, env.id(), retval.clone()));
                                }
                            }

                            // Same as then branch.
                            newenv_tree = else_newenv_tree;
                        }
                    }
                    _ => unreachable!(),
                }
            }
            ast::Statement::While(s) => {
                let mut body_newenv_tree = newenv.tree().clone();
                let mut curr_env = body_newenv_tree.get_mut(env.id()).unwrap();
                let mut body_newenv = curr_env.append(HashMap::new());
                loop {
                    // Evaluate condition.
                    let condition =
                        self.interpret_expression(&s.condition, body_newenv.as_ref())?;
                    match *(condition.0.borrow()) {
                        Value::Bool(b) => {
                            if !b {
                                break;
                            }

                            // Execute body.
                            for stmt in &s.body {
                                let (result_tree, id, retval) =
                                    self.interpret_statement(stmt, body_newenv.as_ref())?;
                                body_newenv_tree = result_tree;
                                body_newenv = body_newenv_tree.get_mut(id).unwrap();
                                if retval.is_some() {
                                    // Reflect effect of assignment.
                                    return Ok((body_newenv_tree, env.id(), retval.clone()));
                                }
                            }
                        }
                        _ => unreachable!(),
                    };
                }

                // Because there may be assignment in body,
                // we must set newenv_tree to body_newenv_tree to
                // exhibit the effect of assignment.
                newenv_tree = body_newenv_tree;
            }
            ast::Statement::Return(ast::ReturnStatement { expr }) => {
                let value = self.interpret_expression(expr, newenv.as_ref())?;
                return Ok((newenv_tree, env.id(), Some(value)));
            }
            ast::Statement::Expression(s) => {
                let _ = self.interpret_expression(&s.expr, newenv.as_ref())?;
            }
        }
        Ok((newenv_tree, env.id(), None))
    }

    pub fn interpret_expression(
        &mut self,
        expr: &ast::Expression,
        env: NodeRef<HashMap<String, InnerMutableValueRef>>,
    ) -> InterpretResult<InnerMutableValueRef> {
        match expr {
            ast::Expression::Array(e) => {
                let elements = e
                    .elements
                    .iter()
                    .map(|x| self.interpret_expression(x, env))
                    .collect::<InterpretResult<Vec<_>>>()?;
                let length = elements.len();
                let value = InnerMutableValueRef(Rc::new(RefCell::new(Value::Array(Array {
                    elements,
                    length,
                }))));
                self.values.insert(value.clone());
                Ok(value)
            }
            ast::Expression::Tuple(e) => {
                let elements = e
                    .elements
                    .iter()
                    .map(|x| self.interpret_expression(x, env))
                    .collect::<InterpretResult<Vec<_>>>()?;
                let value =
                    InnerMutableValueRef(Rc::new(RefCell::new(Value::Tuple(Tuple { elements }))));
                self.values.insert(value.clone());
                Ok(value)
            }
            ast::Expression::Binary(e) => {
                let lhs = self.interpret_expression(e.lhs.as_ref(), env)?;
                let rhs = self.interpret_expression(e.rhs.as_ref(), env)?;
                let lhs_int = match *lhs.0.borrow() {
                    Value::Integer(n) => n,
                    _ => unreachable!(),
                };
                let rhs_int = match *rhs.0.borrow() {
                    Value::Integer(n) => n,
                    _ => unreachable!(),
                };
                let result = match e.op {
                    ast::BinaryOp::Add => Some(lhs_int + rhs_int),
                    ast::BinaryOp::Sub => Some(lhs_int - rhs_int),
                    ast::BinaryOp::Mul => Some(lhs_int * rhs_int),
                    ast::BinaryOp::Div => Some(lhs_int / rhs_int),
                    _ => None,
                };
                let result_bool = match e.op {
                    ast::BinaryOp::Eq => Some(lhs_int == rhs_int),
                    ast::BinaryOp::Ne => Some(lhs_int != rhs_int),
                    ast::BinaryOp::Lt => Some(lhs_int < rhs_int),
                    ast::BinaryOp::Gt => Some(lhs_int > rhs_int),
                    ast::BinaryOp::Le => Some(lhs_int <= rhs_int),
                    ast::BinaryOp::Ge => Some(lhs_int >= rhs_int),
                    _ => None,
                };
                let value = match (result, result_bool) {
                    (Some(i), None) => {
                        InnerMutableValueRef(Rc::new(RefCell::new(Value::Integer(i))))
                    }
                    (None, Some(b)) => InnerMutableValueRef(Rc::new(RefCell::new(Value::Bool(b)))),
                    _ => unreachable!(),
                };
                self.values.insert(value.clone());
                Ok(value)
            }
            ast::Expression::Slice(ast::SliceExpression { base, start, end }) => {
                let array = self.interpret_expression(base.as_ref(), env)?;
                let start = self.interpret_expression(start.as_ref(), env)?;
                let end = self.interpret_expression(end.as_ref(), env)?;
                let start = match *start.0.borrow() {
                    Value::Integer(n) if n >= 0 => n as usize,
                    _ => unreachable!(),
                };
                let end = match *end.0.borrow() {
                    Value::Integer(n) if n >= 0 => n as usize,
                    _ => unreachable!(),
                };
                let value = InnerMutableValueRef(Rc::new(RefCell::new(Value::Slice(Slice {
                    array,
                    start,
                    end,
                }))));
                self.values.insert(value.clone());
                Ok(value)
            }
            ast::Expression::Index(e) => {
                let index = self.interpret_expression(e.index.as_ref(), env)?;
                let index = match *index.0.borrow() {
                    Value::Integer(n) if n >= 0 => n as usize,
                    _ => unreachable!(),
                };
                let base = self.interpret_expression(e.base.as_ref(), env)?;
                match &*base.0.borrow() {
                    Value::Array(a) => Ok(a.elements[index].clone()),
                    Value::Slice(slice) => {
                        let array = &slice.array;
                        match &*array.0.borrow() {
                            Value::Array(a) => Ok(a.elements[slice.start + index].clone()),
                            _ => unreachable!(),
                        }
                    }
                    _ => unreachable!(),
                }
            }
            ast::Expression::Identifier(e) => {
                let value = self.find_value(env, &e.name).cloned().unwrap();
                Ok(value)
            }
            ast::Expression::Integer(e) => {
                let value = InnerMutableValueRef(Rc::new(RefCell::new(Value::Integer(e.value))));
                self.values.insert(value.clone());
                Ok(value)
            }
            ast::Expression::Bool(e) => {
                let value = InnerMutableValueRef(Rc::new(RefCell::new(Value::Bool(e.value))));
                self.values.insert(value.clone());
                Ok(value)
            }
            ast::Expression::Call(e) => {
                let callee = self.interpret_expression(e.callee.as_ref(), env)?;
                let args = e
                    .args
                    .iter()
                    .map(|x| self.interpret_expression(x, env))
                    .collect::<InterpretResult<Vec<_>>>()?;
                match &*callee.0.borrow() {
                    Value::Function(func) => {
                        let func_ast = unsafe { func.ast.as_ref().unwrap() };
                        let arg_names = func_ast
                            .params
                            .iter()
                            .map(|x| x.1.clone())
                            .collect::<Vec<_>>();
                        let env_id = env.id();
                        let mut newenv_tree = env.tree().clone();
                        let mut newenv = newenv_tree.get_mut(env_id).unwrap();
                        for (name, arg) in arg_names.iter().zip(args) {
                            newenv.value().insert(name.clone(), arg.clone());
                        }
                        self.stack.push(StackFrame {
                            func: callee.clone(),
                        });
                        self.interpret_function(func_ast, newenv.as_ref())
                    }
                    _ => unreachable!(),
                }
            }
            ast::Expression::Struct(e) => {
                let field_names = e
                    .fields
                    .iter()
                    .map(|(name, _)| name.clone())
                    .collect::<Vec<_>>();
                let field_exprs = e
                    .fields
                    .iter()
                    .map(|(_, expr)| self.interpret_expression(expr, env))
                    .collect::<InterpretResult<Vec<_>>>()?;
                let fields = field_names
                    .iter()
                    .zip(field_exprs.iter())
                    .map(|(name, expr)| (name.clone(), expr.clone()))
                    .collect::<HashMap<_, _>>();
                let struct_def = self.struct_defs.get(&e.name).unwrap();
                let methods = struct_def
                    .methods
                    .iter()
                    .map(|(_, method)| {
                        (
                            method.name.clone(),
                            InnerMutableValueRef(Rc::new(RefCell::new(Value::Function(
                                Function {
                                    ast: method as *const ast::FunctionDefinition,
                                },
                            )))),
                        )
                    })
                    .collect();
                let value = InnerMutableValueRef(Rc::new(RefCell::new(Value::Struct(Struct {
                    fields,
                    methods,
                }))));
                self.values.insert(value.clone());
                Ok(value)
            }
            ast::Expression::FieldAccess(e) => {
                let base = self.interpret_expression(e.base.as_ref(), env)?;
                match &*base.0.borrow() {
                    Value::Struct(struct_val) => {
                        match struct_val.fields.get(&e.field.name) {
                            Some(val) => {
                                self.values.insert(val.clone());
                                return Ok(val.clone());
                            }
                            None => unreachable!(),
                        };
                    }
                    _ => unreachable!(),
                }
            }
            ast::Expression::MethodAccess(_) => {
                unreachable!(
                    "Method access is desugared to static method access, so it shouldn't appear in the AST"
                )
            }
            ast::Expression::StaticMethodAccess(e) => {
                let struct_def = self.struct_defs.get(&e.struct_name.name).unwrap();
                let (_, method) = struct_def
                    .methods
                    .iter()
                    .find(|(_, method)| method.name == e.method_name.name)
                    .unwrap();
                let method_value =
                    InnerMutableValueRef(Rc::new(RefCell::new(Value::Function(Function {
                        ast: method as *const ast::FunctionDefinition,
                    }))));
                self.values.insert(method_value.clone());
                Ok(method_value.clone())
            }
        }
    }

    pub fn interpret_lvalue_expression<'a>(
        &mut self,
        lval_expr: &ast::Expression,
        mut env: NodeMut<'a, HashMap<String, InnerMutableValueRef>>,
    ) -> InterpretResult<*mut InnerMutableValueRef> {
        match lval_expr {
            ast::Expression::Identifier(e) => Ok(self.find_value(env.as_ref(), &e.name).unwrap()
                as *const InnerMutableValueRef
                as *mut InnerMutableValueRef),
            ast::Expression::Index(e) => {
                let index = self.interpret_expression(e.index.as_ref(), env.as_ref())?;
                let index = match *index.0.borrow() {
                    Value::Integer(n) if n >= 0 => n as usize,
                    _ => unreachable!(),
                };
                let base = self.interpret_lvalue_expression(e.base.as_ref(), env)?;
                let base = unsafe { base.as_mut().unwrap() };
                match &mut *base.0.borrow_mut() {
                    Value::Array(arr) => {
                        return Ok(&mut arr.elements[index] as *mut InnerMutableValueRef);
                    }
                    Value::Slice(slice) => match &mut *slice.array.0.borrow_mut() {
                        Value::Array(arr) => {
                            return Ok(
                                &mut arr.elements[slice.start + index] as *mut InnerMutableValueRef
                            );
                        }
                        _ => unreachable!(),
                    },
                    _ => unreachable!(),
                };
            }
            ast::Expression::FieldAccess(e) => {
                let base = self.interpret_lvalue_expression(e.base.as_ref(), env)?;
                let base = unsafe { base.as_mut().unwrap() };
                match &mut *base.0.borrow_mut() {
                    Value::Struct(struct_val) => {
                        let field_val = struct_val.fields.get_mut(&e.field.name).unwrap();
                        return Ok(field_val);
                    }
                    _ => unreachable!(),
                };
            }
            _ => unreachable!(),
        }
    }
}
