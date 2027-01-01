//! Macros que implementam e despacham os registros da EFD.

/// Macro para implementar a SpedRecordTrait em cada registro.
///
/// Esta macro vincula os campos internos da struct (nivel, bloco, registro, line_number)
/// aos métodos do trait e fornece a implementação de as_any, necessária para o
/// funcionamento do downcast no SpedFile.
#[macro_export]
macro_rules! impl_reg_methods {
    ($struct_name:ident) => {
        impl $crate::SpedRecordTrait for $struct_name {
            #[inline]
            fn line_number(&self) -> usize {
                self.line_number
            }

            #[inline]
            fn registro_name(&self) -> &str {
                &self.registro
            }
        }
    };
}

/// Macro principal de despacho.
#[macro_export]
macro_rules! dispatch_sped_parsers {
    (
        $reg_id:expr, $path:expr, $line:expr, $fields:expr,
        simple => [ $( ($name:literal, $bloco:ident, $registro:ident, $struct:ident) ),* $(,)? ],
        conditional => [ $( ($reg_name:literal, $bloco_name:ident, $cond:expr, $reg_old:ident, $struct_old:ident, $reg_new:ident, $struct_new:ident) ),* $(,)? ]
    ) => {
        match $reg_id {
            $(
                $name => {
                    let parsed = <$struct as $crate::SpedParser>::parse_reg($path, $line, $fields)?;
                    Ok(Some($crate::SpedRecord::$bloco(Box::new($bloco::$registro(parsed.into())))))
                },
            )*
            $(
                $reg_name => {
                    let record = if $cond {
                        let parsed = <$struct_old as $crate::SpedParser>::parse_reg($path, $line, $fields)?;
                        $crate::SpedRecord::$bloco_name(Box::new($bloco_name::$reg_old(parsed.into())))
                    } else {
                        let parsed = <$struct_new as $crate::SpedParser>::parse_reg($path, $line, $fields)?;
                        $crate::SpedRecord::$bloco_name(Box::new($bloco_name::$reg_new(parsed.into())))
                    };
                    Ok(Some(record))
                }
            )*
            _ => {
                log::warn!("[{}:Linha {}] Registro '{}' não suportado.", $path.display(), $line, $reg_id);
                Ok(None)
            }
        }
    };
}
