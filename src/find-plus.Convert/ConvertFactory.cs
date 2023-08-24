using find_plus.Common;
using find_plus.Convert.Document;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Convert
{
	public class ConvertFactory : Singleton<ConvertFactory>
	{
		public Stream ConvertToPdf(string fullPath)
		{
			var fileExtension = Path.GetExtension(fullPath)?.ToLower();
			IDocumentConvert documentConvert;
			switch (fileExtension)
			{
				case ".doc":
				case ".docx":
					documentConvert = new WordToPDF();
					break;
				case ".xls":
				case ".xlsx":
					documentConvert = new ExcelToPDF();
					break;
				case ".ppt":
				case ".pptx":
					documentConvert = new PptToPDF();
					break;
				default:
					return new FileStream(fullPath, FileMode.Open, FileAccess.Read);
			}
			return documentConvert?.ConvertToPDf(fullPath);
		}
	}
}
