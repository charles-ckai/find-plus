namespace find_plus.Common
{
    public class Singleton<T> where T : class, new()
    {
        private static T instance;
        public static T Instance
        {
            get
            {
                Interlocked.CompareExchange<T>(ref instance, new T(), null);
                return instance;
            }
        }
    }
}