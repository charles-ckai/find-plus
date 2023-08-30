using find_plus.Common.Search;
using Syncfusion.DocIO;
using Syncfusion.DocIO.DLS;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search.Searchs
{
	public class DocSearch : SearchBase, ISearch
	{
		public static string[] Extensions => new string[] { ".doc", ".docx", ".rtf" };

		public DocSearch(SearchManager searchManager) : base(searchManager)
		{
		}

		public void StartSearch(SearchFileInfo searchFileInfo, CancellationToken cancellationToken)
		{
			fileInfo = searchFileInfo;
			if (!File.Exists(fileInfo.FullPath)) return;
			FileStream fileStreamPath = new FileStream(fileInfo.FullPath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
			//Opens an existing document from file system through constructor of WordDocument class
			using (WordDocument document = new WordDocument(fileStreamPath, FormatType.Automatic))
			{
				var texts = document.FindAll(searchFileInfo.Keywords, searchFileInfo.MatchCase, searchFileInfo.MatchWholeWord);

				if (texts == null)
					return;
				foreach (var text in texts)
				{
					var ranges = text.GetRanges();
					foreach (var range in ranges)
					{
						
						var sb = new StringBuilder();
						int start=-1;
						GetRelativePath(range, range.Owner, ref sb);
						Type type = typeof(ParagraphItem);
						
						PropertyInfo propertyInfo = type.GetProperty("StartPos", BindingFlags.NonPublic | BindingFlags.Instance);

						if (propertyInfo != null)
						{
							object value = propertyInfo.GetValue(range);
							int.TryParse(value?.ToString(), out start);
						}
						var trimStr = range.OwnerParagraph.Text;
						AddMatch(new SearchDocMatch()
						{
							BeforeString = (start == 0 ? string.Empty : trimStr.Substring(start > 20 ? start - 20 : 0, start > 20 ? 20 : start))?.Trim(),

							AfterString = (trimStr.Substring(start + fileInfo.Keywords.Length, trimStr.Length - start - fileInfo.Keywords.Length > 20 ? 20 : trimStr.Length - start - fileInfo.Keywords.Length))?.Trim(),
							MatchString = range.Text,
							FullPath = fileInfo.FullPath,
							StartTextPositionStr = sb?.ToString()+start.ToString(),
							EndTextPositionStr = sb?.ToString() + (start + range.Text.Length).ToString(),

						});
					}
				}
				//foreach (WSection section in document.Sections)
				//{

				//	//Accesses the Body of section where all the contents in document are apart
				//	WTextBody sectionBody = section.Body;

				//	IterateTextBody(sectionBody);
				//	WHeadersFooters headersFooters = section.HeadersFooters;
				//	//Consider that OddHeader and OddFooter are applied to this document
				//	//Iterates through the TextBody of OddHeader and OddFooter
				//	IterateTextBody(headersFooters.OddHeader);
				//	IterateTextBody(headersFooters.OddFooter);
				//}
				MemoryStream stream = new MemoryStream();
				document.Save(stream, FormatType.Docx);
				//Closes the Word document
				document.Close();
			}
		}

		private void GetRelativePath(Entity entity, Entity owner, ref StringBuilder path)
		{
			if (entity == null || owner == null) return;
			switch (owner.EntityType)
			{
				case EntityType.Paragraph:
					WParagraph paragraph = (WParagraph)owner;
					path.Insert(0,paragraph.ChildEntities.IndexOf(entity) + ";");
					
					GetRelativePath(owner, owner.Owner, ref path);
					break;
				case EntityType.TableCell:
					var cell = (WTableCell)owner;
					path.Insert(0, cell.ChildEntities.IndexOf(entity) + ";");
					GetRelativePath(owner, owner.Owner, ref path);
					break;
				case EntityType.TableRow:
					var row = (WTableRow)owner;
					path.Insert(0, row.ChildEntities.IndexOf(entity) + ";");
					GetRelativePath(owner, owner.Owner, ref path);
					break;
				case EntityType.Table:
					var table = (WTable)owner;
					path.Insert(0, table.ChildEntities.IndexOf(entity) + ";");
					GetRelativePath(owner, owner.Owner, ref path);
					break;
				case EntityType.Section:
					var sec = (WSection)owner;
					path.Insert(0, sec.ChildEntities.IndexOf(entity) + ";");
					GetRelativePath(owner, owner.Owner, ref path);
					break;
				case EntityType.TextBody:
					var text = (WTextBody)owner;
					path.Insert(0, text.ChildEntities.IndexOf(entity) + ";");
					GetRelativePath(owner, owner.Owner, ref path);
					break;

				case EntityType.WordDocument:
					return;

			}
			return;
		}
		private static void IterateTextBody(WTextBody textBody)
		{
			//Iterates through each of the child items of WTextBody
			for (int i = 0; i < textBody.ChildEntities.Count; i++)
			{
				//IEntity is the basic unit in DocIO DOM. 
				//Accesses the body items (should be either paragraph, table or block content control) as IEntity
				IEntity bodyItemEntity = textBody.ChildEntities[i];
				//A Text body has 3 types of elements - Paragraph, Table and Block Content Control
				//Decides the element type by using EntityType
				switch (bodyItemEntity.EntityType)
				{
					case EntityType.Paragraph:
						WParagraph paragraph = bodyItemEntity as WParagraph;




						//Checks for particular style name and removes the paragraph from DOM
						if (paragraph.StyleName == "MyStyle")
						{
							int index = textBody.ChildEntities.IndexOf(paragraph);
							textBody.ChildEntities.RemoveAt(index);
						}
						break;
					case EntityType.Table:
						//Table is a collection of rows and cells
						//Iterates through table's DOM
						IterateTable(bodyItemEntity as WTable);
						break;
					case EntityType.BlockContentControl:
						BlockContentControl blockContentControl = bodyItemEntity as BlockContentControl;

						//Iterates to the body items of Block Content Control.
						IterateTextBody(blockContentControl.TextBody);
						break;
					case EntityType.Comment:
						break;
				}
			}
		}
		private static void IterateTable(WTable table)
		{
			//Iterates the row collection in a table
			foreach (WTableRow row in table.Rows)
			{

				//Iterates the cell collection in a table row
				foreach (WTableCell cell in row.Cells)
				{
					//Table cell is derived from (also a) TextBody
					//Reusing the code meant for iterating TextBody
					IterateTextBody(cell);
				}
			}
		}
	}
}
