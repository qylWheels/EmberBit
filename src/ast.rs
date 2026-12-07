//! Abstract Syntax Tree (AST) definitions for EmberBit.

use crate::types::*;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Module {
    // TODO: Add module name field.
    pub top_definitions: Vec<TopDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TopDefinition {
    Import(ImportDefinition),
    Struct(StructDefinition),
    Interface(InterfaceDefinition),
    Function(FunctionDefinition),
    FunctionTemplate(FunctionTemplateDefinition),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImportDefinition {
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Visibility {
    Public,
    Private,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StructDefinition {
    pub name: String,
    pub fields: Vec<(String, Type)>,
    pub static_methods: Vec<FunctionDefinition>,
    pub methods: Vec<FunctionDefinition>,
    pub interfaces: Vec<(String, Vec<FunctionDefinition>)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionSignature {
    pub name: String,
    pub params: Vec<(String, Type)>,
    pub return_type: Type,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InterfaceDefinition {
    pub name: String,
    pub method_sigs: Vec<FunctionSignature>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionDefinition {
    pub name: String,
    pub params: Vec<(String, Type)>,
    pub return_type: Type,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionTemplateDefinition {
    pub type_variables: Vec<TypeVariable>,
    pub def: FunctionDefinition,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Statement {
    ConstDef(ConstDefStatement),
    VarDef(VarDefStatement),
    Assignment(AssignmentStatement),
    If(IfStatement),
    While(WhileStatement),
    Return(ReturnStatement),
    Expression(ExpressionStatement),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstDefStatement {
    pub name: String,
    pub ty: Option<Type>,
    pub expr: Expression,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VarDefStatement {
    pub name: String,
    pub ty: Option<Type>,
    pub expr: Expression,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssignmentStatement {
    pub lhs: Expression,
    pub rhs: Expression,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IfStatement {
    pub condition: Box<Expression>,
    pub then_branch: Vec<Statement>,
    pub else_branch: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WhileStatement {
    pub condition: Expression,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReturnStatement {
    pub expr: Expression,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExpressionStatement {
    pub expr: Expression,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Expression {
    Array(ArrayExpression),
    Tuple(TupleExpression),
    Binary(BinaryExpression),
    Slice(SliceExpression),
    Index(IndexExpression),
    Call(CallExpression),
    Integer(IntegerLiteral),
    Bool(BoolLiteral),
    Identifier(Identifier),
    Struct(StructExpression),
    AddressOfImmutable(Box<Expression>),
    AddressOfMutable(Box<Expression>),
    FieldAccess(FieldAccessExpression),
    PointerFieldAccess(PointerFieldAccessExpression),
    StaticMethodAccess(StaticMethodAccessExpression),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArrayExpression {
    pub elements: Vec<Expression>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TupleExpression {
    pub elements: Vec<Expression>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,

    // Compare operators.
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BinaryExpression {
    pub lhs: Box<Expression>,
    pub op: BinaryOp,
    pub rhs: Box<Expression>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SliceExpression {
    pub base: Box<Expression>,
    pub start: Box<Expression>,
    pub end: Box<Expression>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IndexExpression {
    pub base: Box<Expression>,
    pub index: Box<Expression>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallExpression {
    pub callee: Box<Expression>,
    pub args: Vec<Expression>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IntegerLiteral {
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BoolLiteral {
    pub value: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Identifier {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StructExpression {
    pub name: String,
    pub fields: Vec<(String, Expression)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FieldAccessExpression {
    pub base: Box<Expression>,
    pub field: Identifier,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PointerFieldAccessExpression {
    pub base: Box<Expression>,
    pub field: Identifier,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StaticMethodAccessExpression {
    pub struct_name: Identifier,
    pub method_name: Identifier,
}
