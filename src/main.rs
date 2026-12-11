mod ast;
mod codegen;
mod desugar;
// mod interpret;
mod parser;
mod semantic;
mod types;

fn main() {
    let mut src = include_str!("test.ebt");
    let mut module = parser::parse_module(&mut src).unwrap();
    let mut checker = semantic::SemanticChecker::new();
    checker.check_module(&mut module).unwrap();
    let mut desugarer = desugar::Desugarer::new(
        checker.type_of_expr.clone(),
        checker.instantiated_func_templates.clone(),
    );
    let desugared_module = desugarer.desugar_module(&module);
    println!("{:#?}", &desugared_module);
    let code_generator = codegen::CodeGenerator::new(&checker);
    let module_tokens = code_generator.generate_module("main", &desugared_module);
    println!("{}", module_tokens.to_file_string().unwrap());
}
