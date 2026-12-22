//! Attribute macros re-exported by `fastrust`.
//!
//! An endpoint attribute turns a free-standing handler into a zero-argument
//! route constructor. The function's extractor and response types describe its
//! OpenAPI operation. The first paragraph of the doc comment becomes the summary;
//! subsequent paragraphs become its description.

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::{
    Attribute, Error, Expr, ExprLit, FnArg, Ident, ItemFn, Lit, LitBool, LitInt, LitStr, Meta, Pat,
    ReturnType, Token, Type, Visibility, bracketed, parse::Parse, parse::ParseStream,
    parse_macro_input, punctuated::Punctuated, visit::Visit,
};

struct Options {
    path: LitStr,
    tags: Vec<LitStr>,
    dependencies: Vec<Type>,
    status: Option<LitInt>,
    summary: Option<LitStr>,
    description: Option<LitStr>,
    operation_id: Option<LitStr>,
    response: Option<Type>,
    responses: Vec<(u16, Type)>,
    deprecated: Option<bool>,
    include_in_schema: bool,
}

impl Parse for Options {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let path: LitStr = input.parse()?;
        let value = path.value();
        if !value.starts_with('/') || value.contains(['?', '#']) {
            return Err(Error::new(
                path.span(),
                "expected a route path starting with '/', without a query or fragment",
            ));
        }
        if value.split('/').any(|part| part.starts_with([':', '*'])) {
            return Err(Error::new(
                path.span(),
                "use '{id}' for a path parameter or '{*rest}' for a catch-all",
            ));
        }
        let mut opts = Self {
            path,
            tags: Vec::new(),
            dependencies: Vec::new(),
            status: None,
            summary: None,
            description: None,
            operation_id: None,
            response: None,
            responses: Vec::new(),
            deprecated: None,
            include_in_schema: true,
        };
        let mut seen = std::collections::HashSet::new();
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            let name = key.to_string();
            if !seen.insert(name.clone()) {
                return Err(Error::new(
                    key.span(),
                    format!("duplicate route option '{name}'"),
                ));
            }
            if name == "deprecated" {
                opts.deprecated = Some(if input.peek(Token![=]) {
                    input.parse::<Token![=]>()?;
                    input.parse::<LitBool>()?.value
                } else {
                    true
                });
                continue;
            }
            input.parse::<Token![=]>()?;
            match &*name {
                "tags" => {
                    let contents;
                    bracketed!(contents in input);
                    opts.tags = Punctuated::<LitStr, Token![,]>::parse_terminated(&contents)?
                        .into_iter()
                        .collect();
                }
                "dependencies" => {
                    let contents;
                    bracketed!(contents in input);
                    opts.dependencies = Punctuated::<Type, Token![,]>::parse_terminated(&contents)?
                        .into_iter()
                        .collect();
                }
                "status" => {
                    let status: LitInt = input.parse()?;
                    if !(200..=399).contains(&status.base10_parse::<u16>()?) {
                        return Err(Error::new(
                            status.span(),
                            "primary status must be 2xx or 3xx (200..=399)",
                        ));
                    }
                    opts.status = Some(status);
                }
                "include_in_schema" => opts.include_in_schema = input.parse::<LitBool>()?.value,
                "summary" => opts.summary = Some(input.parse()?),
                "description" => opts.description = Some(input.parse()?),
                "operation_id" => opts.operation_id = Some(input.parse()?),
                "response" => opts.response = Some(input.parse()?),
                "responses" => {
                    let list;
                    bracketed!(list in input);
                    while !list.is_empty() {
                        let entry;
                        syn::parenthesized!(entry in list);
                        let code: LitInt = entry.parse()?;
                        let status = code.base10_parse::<u16>()?;
                        if !(100..=599).contains(&status) {
                            return Err(Error::new(
                                code.span(),
                                "expected an HTTP status from 100 through 599",
                            ));
                        }
                        if opts.responses.iter().any(|(v, _)| *v == status) {
                            return Err(Error::new(code.span(), "duplicate response status"));
                        }
                        entry.parse::<Token![,]>()?;
                        let ty: Type = entry.parse()?;
                        if !entry.is_empty() {
                            return Err(entry.error("expected (status, ResponseType)"));
                        }
                        opts.responses.push((status, ty));
                        if list.is_empty() {
                            break;
                        }
                        list.parse::<Token![,]>()?;
                    }
                }
                _ => {
                    return Err(Error::new(
                        key.span(),
                        "unknown route option; expected tags, dependencies, status, summary, description, operation_id, response, responses, deprecated, or include_in_schema",
                    ));
                }
            }
        }
        Ok(opts)
    }
}

fn doc_paragraphs(attrs: &[Attribute]) -> (Option<LitStr>, Option<LitStr>) {
    let mut lines = Vec::new();
    for attr in attrs.iter().filter(|a| a.path().is_ident("doc")) {
        if let Meta::NameValue(value) = &attr.meta
            && let Expr::Lit(ExprLit {
                lit: Lit::Str(lit), ..
            }) = &value.value
        {
            let value = lit.value();
            for line in value.lines() {
                lines.push(line.strip_prefix(' ').unwrap_or(line).trim_end().to_owned());
            }
            if value.is_empty() {
                lines.push(String::new());
            }
        }
    }
    let docs = lines.join("\n");
    let docs = docs.trim();
    let (summary, description) = docs.split_once("\n\n").unwrap_or((docs, ""));
    let literal = |s: &str| (!s.is_empty()).then(|| LitStr::new(s, Span::call_site()));
    (
        literal(&summary.split_whitespace().collect::<Vec<_>>().join(" ")),
        literal(description.trim()),
    )
}

fn binding_name(pat: &Pat) -> Option<String> {
    match pat {
        Pat::Ident(binding) => Some(
            binding
                .ident
                .to_string()
                .trim_start_matches("r#")
                .to_owned(),
        ),
        Pat::Reference(binding) => binding_name(&binding.pat),
        Pat::Type(binding) => binding_name(&binding.pat),
        Pat::TupleStruct(binding) if binding.elems.len() == 1 => binding_name(&binding.elems[0]),
        Pat::Paren(binding) => binding_name(&binding.pat),
        _ => None,
    }
}

struct Opaque(bool);
impl<'ast> Visit<'ast> for Opaque {
    fn visit_type_impl_trait(&mut self, _: &'ast syn::TypeImplTrait) {
        self.0 = true;
    }
}

fn expand(method: &str, opts: Options, mut handler: ItemFn) -> syn::Result<TokenStream2> {
    let sig = &handler.sig;
    let blocking = sig.asyncness.is_none();
    if sig.constness.is_some() || sig.unsafety.is_some() || sig.abi.is_some() {
        return Err(Error::new_spanned(
            sig.fn_token,
            "a route handler must be a non-const, safe Rust function",
        ));
    }
    if !sig.generics.params.is_empty() || sig.generics.where_clause.is_some() {
        return Err(Error::new_spanned(
            &sig.generics,
            "generic route handlers cannot describe a concrete HTTP contract",
        ));
    }
    let route_name = sig.ident.clone();
    let handler_name = format_ident!(
        "__fastrust_{}",
        route_name.unraw(),
        span = Span::mixed_site()
    );
    let visibility = std::mem::replace(&mut handler.vis, Visibility::Inherited);
    let factory_attrs: Vec<_> = handler
        .attrs
        .iter()
        .filter(|attr| {
            [
                "doc",
                "cfg",
                "cfg_attr",
                "deprecated",
                "allow",
                "expect",
                "deny",
                "forbid",
                "warn",
            ]
            .iter()
            .any(|key| attr.path().is_ident(key))
        })
        .cloned()
        .collect();
    let (doc_summary, doc_description) = doc_paragraphs(&handler.attrs);
    let include_in_schema = opts.include_in_schema;
    let deprecated = opts.deprecated.unwrap_or_else(|| {
        handler
            .attrs
            .iter()
            .any(|a| a.path().is_ident("deprecated"))
    });
    handler.attrs.retain(|a| !a.path().is_ident("deprecated"));
    let path = opts.path;
    let new_operation = if let Some(id) = opts.operation_id {
        quote! { ::fastrust::Operation::new(#id) }
    } else {
        let name = LitStr::new(&route_name.unraw().to_string(), route_name.span());
        quote! { ::fastrust::Operation::inferred(#name) }
    };
    let dependencies = opts.dependencies;
    let blocking_error = blocking.then(|| quote! { __op.response::<::std::string::String>(500); });
    let summary = opts
        .summary
        .or(doc_summary)
        .map(|val| quote! { __op.summary(#val); });
    let description = opts
        .description
        .or(doc_description)
        .map(|val| quote! { __op.description(#val); });
    let tags = opts.tags;
    let mut inputs = Vec::new();
    let mut arg_types = Vec::new();
    let mut arg_names = Vec::new();
    for (index, arg) in handler.sig.inputs.iter_mut().enumerate() {
        let FnArg::Typed(arg) = arg else {
            return Err(Error::new_spanned(
                arg,
                "route handlers must be free functions, not methods",
            ));
        };
        if let Some(attr) = arg
            .attrs
            .iter()
            .find(|a| a.path().is_ident("cfg") || a.path().is_ident("cfg_attr"))
        {
            return Err(Error::new_spanned(
                attr,
                "put conditional compilation on the whole handler",
            ));
        }
        let undocumented = arg.attrs.iter().any(|a| a.path().is_ident("undocumented"));
        arg.attrs.retain(|a| !a.path().is_ident("undocumented"));
        let ty = &arg.ty;
        if !undocumented {
            let arg_name = binding_name(&arg.pat).unwrap_or_default();
            inputs.push(quote! { __op.input::<#ty>(#arg_name); });
        }
        arg_names.push(format_ident!("__arg_{index}", span = Span::mixed_site()));
        arg_types.push(ty.clone());
    }
    let output: Type = opts.response.unwrap_or_else(|| match &handler.sig.output {
        ReturnType::Default => syn::parse_quote!(()),
        ReturnType::Type(_, ty) => (**ty).clone(),
    });
    let mut opaque = Opaque(false);
    opaque.visit_type(&output);
    let response = if opaque.0 {
        quote! { __op.opaque_output(); }
    } else {
        quote! { __op.output::<#output>(); }
    };

    let status = opts.status.map(|v| v.base10_parse::<u16>()).transpose()?;
    let extra_responses = opts
        .responses
        .iter()
        .map(|(code, ty)| quote! { __op.response::<#ty>(#code); });
    let status_doc = status.map(|v| quote! { __op.status(#v); });
    let into_response = if blocking {
        quote! { ::fastrust::__private::run_sync(move || #handler_name(#(#arg_names),*)).await }
    } else {
        quote! { ::fastrust::axum::response::IntoResponse::into_response(#handler_name(#(#arg_names),*).await) }
    };
    let into_response = quote! { ::fastrust::__private::finish_response(#into_response) };
    let callable = if let Some(code) = status {
        let empty_body = matches!(code, 204 | 205 | 304).then(|| {
            quote! {
                if __response.status().as_u16() == #code {
                    *__response.body_mut() = ::fastrust::axum::body::Body::empty();
                    __response.headers_mut().remove(::fastrust::http::header::CONTENT_LENGTH);
                    __response.headers_mut().remove(::fastrust::http::header::CONTENT_TYPE);
                    __response.headers_mut().remove(::fastrust::http::header::TRANSFER_ENCODING);
                }
            }
        });
        quote! {
            |#(#arg_names: #arg_types),*| async move {
                let mut __response = #into_response;
                if __response.status().is_success() {
                    *__response.status_mut() = ::fastrust::http::StatusCode::from_u16(#code)
                        .expect("validated primary status");
                }
                #empty_body
                __response
            }
        }
    } else {
        quote! { |#(#arg_names: #arg_types),*| async move { #into_response } }
    };
    handler.sig.ident = handler_name;
    let axum_method = Ident::new(method, Span::call_site());
    let http_method = Ident::new(&method.to_ascii_uppercase(), Span::call_site());
    Ok(quote! {
        #(#factory_attrs)*
        #visibility fn #route_name() -> ::fastrust::Route {
            #handler
            let mut __op = #new_operation;
            #(#inputs)*
            #response
            #status_doc
            #blocking_error
            #(#extra_responses)*
            #summary
            #description
            #(__op.tag(#tags);)*
            __op.deprecated(#deprecated);
            ::fastrust::Route::new(
                ::fastrust::http::Method::#http_method,
                #path,
                ::fastrust::axum::routing::#axum_method(#callable),
                __op,
            ).include_in_schema(#include_in_schema) #(.dependency::<#dependencies>())*
        }
    })
}

use syn::ext::IdentExt;

macro_rules! method {
    ($method:ident) => {
        #[doc = concat!("Register a ", stringify!($method), " handler and derive its OpenAPI operation.")]
        #[proc_macro_attribute]
        pub fn $method(args: TokenStream, item: TokenStream) -> TokenStream {
            let opts = parse_macro_input!(args as Options);
            let handler = parse_macro_input!(item as ItemFn);
            expand(stringify!($method), opts, handler)
                .unwrap_or_else(Error::into_compile_error)
                .into()
        }
    };
}
method!(get);
method!(post);
method!(put);
method!(patch);
method!(delete);
method!(head);
method!(options);
method!(trace);

#[cfg(test)]
mod tests {
    use super::*;
    use syn::{parse_quote, parse_str};

    #[test]
    fn rejects_ambiguous_or_invalid_contracts() {
        for (args, expected) in [
            (r#""users""#, "starting with '/'"),
            (r#""/users/:id""#, "'{id}'"),
            (r#""/*rest""#, "catch-all"),
            (r#""/items", tags = [], tags = ["items"]"#, "duplicate"),
            (r#""/items", status = 401"#, "2xx or 3xx"),
            (
                r#""/items", responses = [(404, ()), (404, ())]"#,
                "duplicate response status",
            ),
            (
                r#""/items", responses = [(700, ())]"#,
                "expected an HTTP status",
            ),
            (r#""/items", random = "value""#, "unknown route option"),
        ] {
            let error = parse_str::<Options>(args).err().expect(args);
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    #[test]
    fn preserves_markdown_after_wrapped_summary() {
        let f: ItemFn = parse_quote! {
            /// Return a single
            /// widget.
            ///
            /// The response includes:
            ///
            /// - its stable public ID
            /// - the display name
            async fn widget() {}
        };
        let (summary, description) = doc_paragraphs(&f.attrs);
        assert_eq!(summary.unwrap().value(), "Return a single widget.");
        assert_eq!(
            description.unwrap().value(),
            "The response includes:\n\n- its stable public ID\n- the display name"
        );
    }

    #[test]
    fn dependencies_accept_nested_types_in_order() {
        let opts: Options =
            parse_quote!("/private", dependencies = [Header<Context>, crate::Tenant,]);
        let names: Vec<_> = opts
            .dependencies
            .iter()
            .map(|ty| quote!(#ty).to_string())
            .collect();
        assert_eq!(names, ["Header < Context >", "crate :: Tenant"]);
        assert!(parse_str::<Options>(r#""/private", dependencies = [42]"#).is_err());
    }

    #[test]
    fn recognizes_opaque_types_inside_result() {
        let ty: Type = parse_quote!(Result<impl IntoResponse, ApiError>);
        let mut opaque = Opaque(false);
        opaque.visit_type(&ty);
        assert!(opaque.0);
    }

    #[test]
    fn bad_handler_signatures_point_at_the_handler() {
        for f in [
            parse_quote!(
                const fn const_handler() {}
            ),
            parse_quote!(
                async fn generic<T>() {}
            ),
            parse_quote!(
                async fn receiver(&self) {}
            ),
        ] {
            let result = expand("get", parse_quote!("/"), f);
            assert!(result.is_err());
        }
    }
}
